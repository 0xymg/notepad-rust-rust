(comment) @comment
(operation_type) @keyword
["schema" "type" "input" "interface" "union" "enum" "implements" "scalar"
 "extend" "fragment" "directive" "on" "repeatable"] @keyword
(operation_definition (name) @function)
(field (name) @property)
(field_definition (name) @property)
(argument (name) @attribute)
(directive (name) @attribute)
(named_type (name) @type)
(object_type_definition (name) @type)
(fragment_name) @function
(variable) @variable
(string_value) @string
[(int_value) (float_value)] @number
(boolean_value) @boolean
(null_value) @constant
