(method_declaration
  name: (identifier) @function.method)
(method_invocation
  name: (identifier) @function.method)
(super) @function.builtin

(field_declaration
  declarator: (variable_declarator
                name: (identifier) @variable.field))

(annotation
  name: (identifier) @attribute)
(marker_annotation
  name: (identifier) @attribute)

(type_identifier) @type

(interface_declaration
  name: (identifier) @type)
(class_declaration
  name: (identifier) @type)
(enum_declaration
  name: (identifier) @type)

(constructor_declaration
  name: (identifier) @type)

[(boolean_type)
  (integral_type)
  (floating_point_type)
  (void_type)] @type.builtin

(identifier) @variable
(this) @variable.builtin

[(hex_integer_literal)
  (decimal_integer_literal)
  (octal_integer_literal)
  (decimal_floating_point_literal)
  (hex_floating_point_literal)] @number

[(character_literal)
  (string_literal)] @string

[(true)
  (false)
  (null_literal)] @constant.builtin

[(line_comment)
  (block_comment)] @comment

["abstract" "assert" "break" "case" "catch" "class" "continue"
 "default" "do" "else" "enum" "exports" "extends" "final" "finally"
 "for" "if" "implements" "import" "instanceof" "interface" "module"
 "native" "new" "non-sealed" "open" "opens" "package" "private"
 "protected" "provides" "public" "requires" "return" "sealed" "static"
 "strictfp" "switch" "synchronized" "throw" "throws" "to" "transient"
 "transitive" "try" "uses" "volatile" "while" "with"] @keyword
