(class_declaration name: (_) @name) @definition.class

(function_declaration name: (_) @name) @definition.function

(generator_function_declaration name: (_) @name) @definition.function

((method_definition name: (_) @name) @definition.method
  (#not-eq? @name "constructor"))

((method_definition name: (_) @name) @definition.constructor
  (#eq? @name "constructor"))

(program
  (lexical_declaration
    (variable_declarator name: (identifier) @name) @definition.variable))

(program
  (variable_declaration
    (variable_declarator name: (identifier) @name) @definition.variable))

(program
  (export_statement
    (lexical_declaration
      (variable_declarator name: (identifier) @name) @definition.variable)))

(program
  (export_statement
    (variable_declaration
      (variable_declarator name: (identifier) @name) @definition.variable)))
