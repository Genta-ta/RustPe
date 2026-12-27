(translation_unit) @local.scope
(function_definition
  body: (_) @local.scope)
(compound_statement) @local.scope
(for_statement) @local.scope
(while_statement) @local.scope
(do_statement) @local.scope
(if_statement) @local.scope
(switch_statement) @local.scope
(class_specifier
  body: (_) @local.scope.members)
(struct_specifier
  body: (_) @local.scope.members)
(union_specifier
  body: (_) @local.scope.members)
(enum_specifier
  body: (_) @local.scope.members)
(namespace_definition
  body: (_) @local.scope.members)
(try_block) @local.scope
(catch_clause) @local.scope
