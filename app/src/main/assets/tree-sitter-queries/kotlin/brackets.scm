(block
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(class_body
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(lambda_literal
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(function_body
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(when_body
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(array_initializer
  "{" @editor.brackets.open
  "}" @editor.brackets.close)

(expression
  "(" @editor.brackets.open
  ")" @editor.brackets.close)

(value_arguments
  "(" @editor.brackets.open
  ")" @editor.brackets.close)

(type_arguments
  "<" @editor.brackets.open
  ">" @editor.brackets.close)

(type_parameters
  "<" @editor.brackets.open
  ">" @editor.brackets.close)
