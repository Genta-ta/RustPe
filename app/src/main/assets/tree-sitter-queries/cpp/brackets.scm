(compound_statement
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(struct_specifier
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(union_specifier
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(enum_specifier
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(class_specifier
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(initializer_list
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(namespace_definition
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(argument_list
  "(" @editor.brackets.open
  ")" @editor.brackets.close)

(parameter_list
  "(" @editor.brackets.open
  ")" @editor.brackets.close)

(subscript_expression
  "[" @editor.brackets.open
  "]" @editor.brackets.close)

(template_argument_list
  "<" @editor.brackets.open
  ">" @editor.brackets.close)

(template_parameter_list
  "<" @editor.brackets.open
  ">" @editor.brackets.close)
