package com.fc.rustpe

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.Settings
import android.text.Editable
import android.text.InputType
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AlertDialog
import com.fc.rustpe.bridge.NativeCore
import com.fc.rustpe.service.SessionsService
import java.io.File

/**
 * M1: explorer filesystem + code editor dengan syntax highlighting tree-sitter.
 * M2: panel terminal yang mencerminkan 1 sesi live Termux lewat socket loopback
 *     di `SessionsService` (Rust), tanpa proot/root/penyalinan filesystem.
 */
class MainActivity : AppCompatActivity() {
    private lateinit var pathLabel: TextView
    private lateinit var infoLabel: TextView
    private lateinit var fileList: ListView
    private lateinit var editor: EditText
    private lateinit var listAdapter: ArrayAdapter<String>
    private lateinit var body: LinearLayout
    private lateinit var terminalPanel: LinearLayout
    private lateinit var termStatus: TextView
    private lateinit var termOutput: TextView
    private lateinit var termScroll: ScrollView
    private lateinit var termInput: EditText
    private lateinit var codeBtn: Button
    private lateinit var termBtn: Button

    private lateinit var rootDir: File
    private var currentDir: File = File("/")
    private var currentFile: File? = null
    private var entries: List<NativeCore.FsEntry> = emptyList()
    private var showingParent = false
    private var applyingHighlight = false

    private val mainHandler = Handler(Looper.getMainLooper())
    private val highlightRunnable = Runnable { applyHighlight() }

    // Terminal state (mirror 1 sesi Termux)
    private var sessions: SessionsService? = null
    private var wasConnected = false
    private var shownCommand = ""
    private var terminalMode = false
    private val termLines = ArrayList<SpannableStringBuilder>()
    private var termCurrent = SpannableStringBuilder()
    private var termColor: Int? = null
    private var escState = 0 // 0=NORMAL, 1=ESC, 2=CSI, 3=OSC
    private val escBuf = StringBuilder()
    private val terminalPoll = object : Runnable {
        override fun run() {
            pollTerminal()
            mainHandler.postDelayed(this, 80)
        }
    }

    private val serviceConnection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, binder: IBinder?) {
            sessions = (binder as? SessionsService.LocalBinder)?.getService()
            updateTerminalStatus()
            if (terminalMode) ensureMirror()
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            sessions = null
        }
    }

    private val colors = mapOf(
        "keyword" to Color.parseColor("#CBA6F7"),
        "string" to Color.parseColor("#A6E3A1"),
        "comment" to Color.parseColor("#6C7086"),
        "number" to Color.parseColor("#FAB387"),
        "type" to Color.parseColor("#89DDFF"),
        "function" to Color.parseColor("#89B4FA"),
        "variable" to Color.parseColor("#CDD6F4"),
        "property" to Color.parseColor("#F9E2AF"),
        "operator" to Color.parseColor("#94E2D5"),
    )

    private val ansiColors = intArrayOf(
        Color.parseColor("#45475A"), // 30 black
        Color.parseColor("#F38BA8"), // 31 red
        Color.parseColor("#A6E3A1"), // 32 green
        Color.parseColor("#F9E2AF"), // 33 yellow
        Color.parseColor("#89B4FA"), // 34 blue
        Color.parseColor("#CBA6F7"), // 35 magenta
        Color.parseColor("#94E2D5"), // 36 cyan
        Color.parseColor("#CDD6F4"), // 37 white
        Color.parseColor("#6C7086"), // 90 bright black
        Color.parseColor("#F38BA8"), // 91 bright red
        Color.parseColor("#A6E3A1"), // 92 bright green
        Color.parseColor("#F9E2AF"), // 93 bright yellow
        Color.parseColor("#89B4FA"), // 94 bright blue
        Color.parseColor("#CBA6F7"), // 95 bright magenta
        Color.parseColor("#94E2D5"), // 96 bright cyan
        Color.parseColor("#EFF1F5"), // 97 bright white
    )

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        rootDir = storageRoot()
        currentDir = rootDir

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#1E1E2E"))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(8, 6, 8, 6)
            setBackgroundColor(Color.parseColor("#313244"))
        }
        pathLabel = TextView(this).apply {
            setTextColor(Color.parseColor("#CDD6F4"))
            textSize = 12f
            maxLines = 1
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        codeBtn = button("Code") { setTerminalMode(false) }
        termBtn = button("Term") { setTerminalMode(true) }
        val saveBtn = button("Save") { saveCurrentFile() }
        val newBtn = button("New") { promptNewFile() }
        val storageBtn = button("Storage") { requestStorageAccess() }
        topBar.addView(pathLabel)
        topBar.addView(codeBtn)
        topBar.addView(termBtn)
        topBar.addView(saveBtn)
        topBar.addView(newBtn)
        if (needsStoragePermission()) topBar.addView(storageBtn)
        root.addView(topBar)

        infoLabel = TextView(this).apply {
            setTextColor(Color.parseColor("#A6ADC8"))
            textSize = 11f
            setPadding(12, 4, 12, 4)
            setBackgroundColor(Color.parseColor("#181825"))
        }
        root.addView(infoLabel)

        body = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
        }

        listAdapter = ArrayAdapter(this, android.R.layout.simple_list_item_1, mutableListOf<String>())
        fileList = ListView(this).apply {
            adapter = listAdapter
            setBackgroundColor(Color.parseColor("#181825"))
            divider = ColorDrawable(Color.parseColor("#313244"))
            dividerHeight = 1
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 0.35f)
        }
        fileList.setOnItemClickListener { _, _, position, _ -> onFileClicked(position) }

        editor = EditText(this).apply {
            typeface = Typeface.MONOSPACE
            textSize = 13f
            setTextColor(Color.parseColor("#CDD6F4"))
            setBackgroundColor(Color.parseColor("#1E1E2E"))
            setPadding(12, 8, 12, 8)
            gravity = Gravity.TOP
            isHorizontalScrollBarEnabled = true
            isVerticalScrollBarEnabled = true
            setHorizontallyScrolling(true)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 0.65f)
        }
        editor.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                if (applyingHighlight) return
                mainHandler.removeCallbacks(highlightRunnable)
                mainHandler.postDelayed(highlightRunnable, 120)
            }
        })

        body.addView(fileList)
        body.addView(editor)
        root.addView(body)

        terminalPanel = buildTerminalPanel()
        terminalPanel.visibility = View.GONE
        root.addView(terminalPanel)
        setContentView(root)

        infoLabel.text = "${NativeCore.version}  |  ready=${NativeCore.isReady}"
        navigate(rootDir)
        if (intent.getBooleanExtra("auto_term", false)) {
            setTerminalMode(true)
        }
        bindService(Intent(this, SessionsService::class.java), serviceConnection, Context.BIND_AUTO_CREATE)
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(highlightRunnable)
        mainHandler.removeCallbacks(terminalPoll)
        runCatching { unbindService(serviceConnection) }
        super.onDestroy()
    }

    private fun buildTerminalPanel(): LinearLayout {
        val panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#11111B"))
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
        }
        termStatus = TextView(this).apply {
            setTextColor(Color.parseColor("#A6ADC8"))
            textSize = 11f
            setPadding(12, 6, 12, 6)
            setBackgroundColor(Color.parseColor("#181825"))
        }
        panel.addView(termStatus)

        termOutput = TextView(this).apply {
            typeface = Typeface.MONOSPACE
            textSize = 12f
            setTextColor(Color.parseColor("#CDD6F4"))
            setPadding(12, 8, 12, 8)
        }
        termScroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#11111B"))
            addView(termOutput)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
        }
        panel.addView(termScroll)

        val inputRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(8, 6, 8, 6)
            setBackgroundColor(Color.parseColor("#313244"))
        }
        termInput = EditText(this).apply {
            hint = "perintah shell..."
            typeface = Typeface.MONOSPACE
            textSize = 13f
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            setTextColor(Color.parseColor("#CDD6F4"))
            setSingleLine(true)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
            setOnEditorActionListener { _, _, _ ->
                sendTerminalInput()
                true
            }
        }
        inputRow.addView(termInput)
        inputRow.addView(button("Enter") { sendTerminalInput() })
        inputRow.addView(button("^C") { sendTerminalText("\u0003") })
        inputRow.addView(button("Tab") { sendTerminalText("\t") })
        inputRow.addView(button("Cmd") { copyMirrorCommand() })
        inputRow.addView(button("Script") { copyMirrorScript() })
        inputRow.addView(button("Reset") { restartMirror() })
        panel.addView(inputRow)
        return panel
    }

    private fun button(label: String, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            textSize = 11f
            setPadding(8, 4, 8, 4)
            isAllCaps = false
            setOnClickListener { onClick() }
        }

    private fun needsStoragePermission(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && !Environment.isExternalStorageManager()

    private fun storageRoot(): File =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && !Environment.isExternalStorageManager()) {
            filesDir
        } else {
            Environment.getExternalStorageDirectory()
        }

    private fun requestStorageAccess() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        try {
            startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {
                data = android.net.Uri.parse("package:$packageName")
            })
        } catch (_: Exception) {
            startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION))
        }
    }

    private fun setTerminalMode(on: Boolean) {
        terminalMode = on
        body.visibility = if (on) View.GONE else View.VISIBLE
        terminalPanel.visibility = if (on) View.VISIBLE else View.GONE
        pathLabel.text = if (on) "terminal" else currentDir.absolutePath
        updateTerminalStatus()
        if (on) {
            mainHandler.removeCallbacks(terminalPoll)
            mainHandler.post(terminalPoll)
            ensureMirror()
        } else {
            mainHandler.removeCallbacks(terminalPoll)
        }
    }

    private fun updateTerminalStatus() {
        val svc = sessions
        if (svc == null) {
            termStatus.text = "Menghubungkan ke SessionsService..."
            return
        }
        val info = runCatching { svc.mirrorStatus() }.getOrNull()
        termStatus.text = when {
            info == null -> "Mirror belum siap"
            info.connected -> "Mirror Termux aktif · 1 sesi (${info.cols}x${info.rows})"
            else -> "Menunggu Termux · port ${info.port} (tombol Cmd = salin perintah)"
        }
    }

    /** Tampilkan perintah siap tempel sekali per port/token, atau saat terputus. */
    private fun ensureMirror() {
        val svc = sessions ?: return
        val info = runCatching { svc.mirrorStatus() }.getOrNull() ?: return
        if (info.connected) {
            if (!wasConnected) {
                appendTerminalText("\r\n[Mirror Termux tersambung · 1 sesi live]\r\n")
            }
            wasConnected = true
            shownCommand = ""
            updateTerminalStatus()
            return
        }
        if (wasConnected) {
            appendTerminalText("\r\n[Mirror Termux terputus — jalankan lagi perintah di Termux]\r\n")
            wasConnected = false
        }
        if (shownCommand != info.command) {
            shownCommand = info.command
            appendTerminalText(
                "\r\n[RustPE mirror · jalankan di Termux (tanpa root, tanpa proot):]\r\n" +
                    "${info.command}\r\n" +
                    "[atau tekan Cmd untuk menyalin perintah / Script untuk menyalin script]\r\n"
            )
        }
        updateTerminalStatus()
    }

    private fun copyToClipboard(label: String, text: String) {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText(label, text))
        toast("$label disalin")
    }

    private fun copyMirrorCommand() {
        val info = runCatching { sessions?.mirrorStatus() }.getOrNull()
        if (info == null) {
            toast("Mirror belum siap")
            return
        }
        copyToClipboard("Perintah Termux", info.command)
    }

    private fun copyMirrorScript() {
        val script = runCatching { sessions?.mirrorScript() }.getOrNull()
        if (script == null) {
            toast("Mirror belum siap")
            return
        }
        copyToClipboard("Script Termux", script)
    }

    private fun restartMirror() {
        val svc = sessions ?: return
        try {
            svc.mirrorStop()
            val info = svc.mirrorStatus()
            wasConnected = false
            shownCommand = ""
            appendTerminalText("\r\n[Mirror dimulai ulang · port ${info.port}]\r\n")
            ensureMirror()
        } catch (e: Exception) {
            toast("Gagal mulai ulang mirror: ${e.message}")
        }
    }

    private fun sendTerminalInput() {
        val text = termInput.text?.toString().orEmpty()
        termInput.setText("")
        sendTerminalText("$text\n")
    }

    private fun sendTerminalText(text: String) {
        val svc = sessions
        if (svc == null || !runCatching { svc.mirrorStatus().connected }.getOrDefault(false)) {
            toast("Mirror belum tersambung — jalankan perintah di Termux")
            return
        }
        try {
            svc.mirrorWrite(text)
        } catch (e: Exception) {
            toast("Gagal mengirim input: ${e.message}")
        }
    }

    private fun pollTerminal() {
        val svc = sessions ?: return
        try {
            val was = wasConnected
            val info = svc.mirrorStatus()
            val out = svc.mirrorRead()
            if (out.isNotEmpty()) appendTerminalText(out)
            if (was != info.connected) {
                ensureMirror()
            }
        } catch (e: Exception) {
            appendTerminalText("\r\n[Mirror error: ${e.message}]\r\n")
            mainHandler.removeCallbacks(terminalPoll)
        }
    }

    /** Parser ANSI/VT100 ringkas (SGR warna, CR/LF, BS, TAB, CSI clear). */
    private fun appendTerminalText(text: String) {
        for (ch in text) {
            when (escState) {
                1 -> { // ESC
                    escState = when (ch) {
                        '[' -> { escBuf.clear(); 2 }
                        ']' -> { escBuf.clear(); 3 }
                        else -> 0
                    }
                }
                2 -> { // CSI
                    if (ch in '@'..'~') {
                        handleCsi(ch, escBuf.toString())
                        escBuf.clear()
                        escState = 0
                    } else if (escBuf.length < 32) {
                        escBuf.append(ch)
                    }
                }
                3 -> { // OSC (judul window dll.)
                    if (ch == '\u0007' || ch == '\u001b') escState = 0
                }
                else -> {
                    when (ch) {
                        '\u001b' -> escState = 1
                        '\r' -> {}
                        '\n' -> {
                            termLines.add(termCurrent)
                            termCurrent = SpannableStringBuilder()
                            if (termLines.size > 300) termLines.removeAt(0)
                        }
                        '\b' -> if (termCurrent.isNotEmpty()) termCurrent.delete(termCurrent.length - 1, termCurrent.length)
                        '\t' -> appendTerminalChar(' ')
                        else -> if (ch >= ' ') appendTerminalChar(ch)
                    }
                }
            }
        }
        val rendered = SpannableStringBuilder()
        for ((i, line) in termLines.withIndex()) {
            if (i > 0) rendered.append('\n')
            rendered.append(line)
        }
        if (termCurrent.isNotEmpty()) {
            if (rendered.isNotEmpty()) rendered.append('\n')
            rendered.append(termCurrent)
        }
        termOutput.text = rendered
        termScroll.post { termScroll.fullScroll(View.FOCUS_DOWN) }
    }

    private fun appendTerminalChar(ch: Char) {
        val start = termCurrent.length
        termCurrent.append(ch)
        termColor?.let {
            termCurrent.setSpan(ForegroundColorSpan(it), start, start + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    private fun handleCsi(final: Char, params: String) {
        when (final) {
            'm' -> {
                val parts = params.split(';').map { it.toIntOrNull() ?: 0 }
                var i = 0
                while (i < parts.size) {
                    when (val p = parts[i]) {
                        0 -> termColor = null
                        39 -> termColor = null
                        in 30..37 -> termColor = ansiColors[p - 30]
                        in 90..97 -> termColor = ansiColors[p - 90 + 8]
                        38 -> {
                            if (i + 2 < parts.size && parts[i + 1] == 5) {
                                val idx = parts[i + 2]
                                termColor = ansiColors.getOrNull(idx) ?: Color.parseColor("#CDD6F4")
                                i += 2
                            }
                        }
                    }
                    i++
                }
            }
            'J' -> if (params == "2" || params == "3") {
                termLines.clear()
                termCurrent.clear()
            }
            'K' -> termCurrent.clear()
        }
    }

    private fun navigate(dir: File) {
        currentDir = dir
        currentFile = null
        pathLabel.text = dir.absolutePath
        try {
            entries = NativeCore.listDir(dir.absolutePath)
            showingParent = dir.absolutePath != rootDir.absolutePath && dir.parentFile != null
            val labels = mutableListOf<String>()
            if (showingParent) labels.add("../")
            for (e in entries) {
                labels.add(if (e.isDir) "📁 ${e.name}/" else "📄 ${e.name} (${e.size})")
            }
            listAdapter.clear()
            listAdapter.addAll(labels)
            listAdapter.notifyDataSetChanged()
        } catch (e: Exception) {
            entries = emptyList()
            listAdapter.clear()
            listAdapter.notifyDataSetChanged()
            toast("Gagal membaca dir: ${e.message}")
        }
        editor.setText("")
        infoLabel.text = "${NativeCore.version}  |  ${entries.size} entri"
    }

    private fun onFileClicked(position: Int) {
        if (showingParent && position == 0) {
            currentDir.parentFile?.let { navigate(it) }
            return
        }
        val idx = if (showingParent) position - 1 else position
        val entry = entries.getOrNull(idx) ?: return
        val file = File(entry.path)
        if (entry.isDir) {
            navigate(file)
            return
        }
        openFile(file)
    }

    private fun openFile(file: File) {
        try {
            val content = NativeCore.readText(file.absolutePath)
            currentFile = file
            applyingHighlight = true
            editor.setText(content)
            applyingHighlight = false
            editor.setSelection(0)
            applyHighlight()
            val lang = NativeCore.languageName(file.absolutePath)
            infoLabel.text = "${file.name}  |  ${content.lineSequence().count()} baris  |  lang=${lang.ifEmpty { "plain" }}"
        } catch (e: Exception) {
            toast("Gagal membuka file: ${e.message}")
        }
    }

    private fun applyHighlight() {
        val file = currentFile
        val text = editor.text?.toString() ?: return
        if (file == null || text.isEmpty()) return
        try {
            val spans = NativeCore.highlight(file.absolutePath, text)
            val spannable = editor.text as? Spannable ?: return
            spannable.getSpans(0, spannable.length, ForegroundColorSpan::class.java)
                .forEach { spannable.removeSpan(it) }
            applyingHighlight = true
            for (s in spans) {
                if (s.start in 0..text.length && s.end in s.start..text.length) {
                    val color = colors[s.kind] ?: continue
                    spannable.setSpan(
                        ForegroundColorSpan(color),
                        s.start,
                        s.end,
                        Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
                    )
                }
            }
        } catch (e: Exception) {
            toast("Highlight error: ${e.message}")
        } finally {
            applyingHighlight = false
        }
    }

    private fun saveCurrentFile() {
        val file = currentFile
        if (file == null) {
            toast("Buka file dulu sebelum save")
            return
        }
        try {
            val written = NativeCore.writeText(file.absolutePath, editor.text.toString())
            toast("Tersimpan: $written byte")
        } catch (e: Exception) {
            toast("Gagal menyimpan: ${e.message}")
        }
    }

    private fun promptNewFile() {
        val input = EditText(this).apply {
            hint = "nama file, mis. Main.java"
            inputType = InputType.TYPE_CLASS_TEXT
            setTextColor(Color.parseColor("#CDD6F4"))
        }
        AlertDialog.Builder(this)
            .setTitle("File baru di ${currentDir.name}")
            .setView(input)
            .setPositiveButton("Buat") { _, _ ->
                val name = input.text.toString().trim()
                if (name.isEmpty() || name.contains('/')) {
                    toast("Nama file tidak valid")
                    return@setPositiveButton
                }
                val file = File(currentDir, name)
                try {
                    if (file.exists()) {
                        toast("File sudah ada")
                        return@setPositiveButton
                    }
                    NativeCore.writeText(file.absolutePath, "")
                    navigate(currentDir)
                    openFile(file)
                } catch (e: Exception) {
                    toast("Gagal membuat file: ${e.message}")
                }
            }
            .setNegativeButton("Batal", null)
            .show()
    }

    private fun toast(message: String) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show()
    }
}
