(program) @local.scope
(class_body) @local.scope.members
(block) @local.scope

(local_variable_declaration
  declarator: (variable_declarator
                name: (identifier) @local.definition))
(formal_parameter
  name: (identifier) @local.definition)

(field_declaration
  declarator: (variable_declarator
                name: (identifier) @local.definition))

(identifier) @local.reference
