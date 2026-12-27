(translation_unit) @local.scope
(function_definition
  body: (_) @local.scope)
(compound_statement) @local.scope
(for_statement) @local.scope
(while_statement) @local.scope
(do_statement) @local.scope
(if_statement) @local.scope
(switch_statement) @local.scope
(struct_specifier
  body: (_) @local.scope.members)
(union_specifier
  body: (_) @local.scope.members)
(enum_specifier
  body: (_) @local.scope.members)
