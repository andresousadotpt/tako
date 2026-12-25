(integer_literal) @number
(float_literal) @number
(self) @keyword
(use_declaration
  argument: (scoped_identifier
    name: (identifier) @type
    (#match? @type "^[A-Z].*[a-z]")))
(use_list
  (identifier) @type
  (#match? @type "^[A-Z].*[a-z]"))
(ERROR
  "fn"
  .
  (identifier) @function)
