(simple_identifier) @variable
(this_expression) @variable.builtin
(super_expression) @variable.builtin
(class_parameter (simple_identifier) @property)
(class_body (property_declaration (variable_declaration (simple_identifier) @property)))
(_ (navigation_suffix (simple_identifier) @property))
(enum_entry (simple_identifier) @constant)
(type_identifier) @type
(package_header . (identifier)) @namespace
(import_header "import" @include)
(label) @label

(function_declaration . (simple_identifier) @function)
(getter ("get") @function.builtin)
(setter ("set") @function.builtin)
(primary_constructor) @constructor
(secondary_constructor ("constructor") @constructor)
(constructor_invocation (user_type (type_identifier) @constructor))
(anonymous_initializer ("init") @constructor)
(parameter (simple_identifier) @parameter)
(parameter_with_optional_type (simple_identifier) @parameter)
(lambda_literal (lambda_parameters (variable_declaration (simple_identifier) @parameter)))
(call_expression . (simple_identifier) @function)
(call_expression (navigation_expression (navigation_suffix (simple_identifier) @function) . ))

[
  (line_comment) (multiline_comment) (shebang_line)
] @comment
(real_literal) @float
[(integer_literal) (long_literal) (hex_literal) (bin_literal) (unsigned_literal)] @number
[(null_literal) (boolean_literal)] @boolean
(character_literal) @character
(string_literal) @string
(character_escape_seq) @string.escape

(type_alias "typealias" @keyword)
[(class_modifier) (member_modifier) (function_modifier) (property_modifier)
 (platform_modifier) (variance_modifier) (parameter_modifier) (visibility_modifier)
 (reification_modifier) (inheritance_modifier)] @keyword
["val" "var" "enum" "class" "object" "interface"] @keyword
("fun") @keyword.function
(jump_expression) @keyword.return
["if" "else" "when"] @conditional
["for" "do" "while"] @repeat
["try" "catch" "throw" "finally"] @exception

(annotation "@" @attribute (use_site_target)? @attribute)
(annotation (user_type (type_identifier) @attribute))
(file_annotation "@" @attribute "file" @attribute ":" @attribute)

[
  "!" "!=" "!==" "=" "==" "===" ">" ">=" "<" "<=" "||" "&&"
  "+" "++" "+=" "-" "--" "-=" "*" "*=" "/" "/=" "%" "%="
  "?." "?:" "!!" "is" "in" "as" "as?" ".." "..<" "->"
] @operator
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["." "," ";" ":" "::"] @punctuation.delimiter

(string_literal
  (interpolation_identifier_start) @punctuation.special
  (interpolated_identifier) @none)
(string_literal
  (interpolation_expression_start) @punctuation.special
  (interpolated_expression) @none
  (interpolation_expression_end) @punctuation.special)
