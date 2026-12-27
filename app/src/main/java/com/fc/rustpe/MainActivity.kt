package com.fc.rustpe

import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.Editable
import android.text.Spannable
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import com.fc.rustpe.bridge.NativeCore
import java.io.File

/**
 * M1: explorer filesystem + code editor dengan syntax highlighting
 * yang dihitung oleh `rustpe_editor` (tree-sitter) melalui JNI.
 */
class MainActivity : AppCompatActivity() {
    private lateinit var pathLabel: TextView
    private lateinit var infoLabel: TextView
    private lateinit var fileList: ListView
    private lateinit var editor: EditText
    private lateinit var listAdapter: ArrayAdapter<String>

    private lateinit var rootDir: File
    private var currentDir: File = File("/")
    private var currentFile: File? = null
    private var entries: List<NativeCore.FsEntry> = emptyList()
    private var showingParent = false
    private var applyingHighlight = false

    private val mainHandler = Handler(Looper.getMainLooper())
    private val highlightRunnable = Runnable { applyHighlight() }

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
            setPadding(12, 8, 12, 8)
            setBackgroundColor(Color.parseColor("#313244"))
        }
        pathLabel = TextView(this).apply {
            setTextColor(Color.parseColor("#CDD6F4"))
            textSize = 13f
            maxLines = 1
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        val saveBtn = button("Save") { saveCurrentFile() }
        val newBtn = button("New") { promptNewFile() }
        val storageBtn = button("Storage") { requestStorageAccess() }
        topBar.addView(pathLabel)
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

        val body = LinearLayout(this).apply {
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
        setContentView(root)

        infoLabel.text = "${NativeCore.version}  |  ready=${NativeCore.isReady}"
        navigate(rootDir)
    }

    private fun button(label: String, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            textSize = 12f
            setPadding(10, 4, 10, 4)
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
            inputType = android.text.InputType.TYPE_CLASS_TEXT
            setTextColor(Color.parseColor("#CDD6F4"))
        }
        androidx.appcompat.app.AlertDialog.Builder(this)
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
