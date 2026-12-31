use tree_sitter::Language;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    CSharp,
    Go,
    TypeScript,
    Tsx,
    Python,
}

pub struct Words {
    pub functions: &'static [&'static str],
    pub function_values: &'static [&'static str],
    pub parameters: &'static [&'static str],
    pub always_given: &'static [&'static str],
    pub constants: &'static [&'static str],
    pub members_need_no_owner: bool,
    bindings: &'static [(&'static str, &'static str)],
}

const CSHARP: Words = Words {
    functions: &[
        "method_declaration", "local_function_statement", "property_declaration", "constructor_declaration",
        "operator_declaration", "accessor_declaration",
    ],
    function_values: &[],
    parameters: &["parameter_list"],
    always_given: &[],
    constants: &["field_declaration"],
    members_need_no_owner: true,
    bindings: &[
        ("parameter", "name"),
        ("variable_declarator", "name"),
        ("declaration_pattern", "name"),
        ("declaration_expression", "name"),
        ("foreach_statement", "left"),
        ("from_clause", "name"),
        ("let_clause", "*"),
        ("catch_declaration", "name"),
        ("recursive_pattern", "name"),
        ("implicit_parameter", "*"),
        ("parenthesized_variable_designation", "name"),
        ("tuple_pattern", "name"),
        ("lambda_expression", "parameters"),
        ("var_pattern", "name"),
    ],
};

const GO: Words = Words {
    functions: &["function_declaration", "method_declaration"],
    function_values: &[],
    parameters: &["parameter_list"],
    always_given: &[],
    constants: &["const_spec", "var_spec"],
    members_need_no_owner: false,
    bindings: &[
        ("parameter_declaration", "name"),
        ("variadic_parameter_declaration", "name"),
        ("short_var_declaration", "left"),
        ("range_clause", "left"),
        ("var_spec", "name"),
        ("const_spec", "name"),
        ("type_switch_statement", "alias"),
        ("receive_statement", "left"),
    ],
};

const TYPESCRIPT: Words = Words {
    functions: &["function_declaration", "method_definition", "generator_function_declaration", "variable_declarator"],
    function_values: &["arrow_function", "function_expression"],
    parameters: &["formal_parameters"],
    always_given: &["this"],
    constants: &["variable_declarator"],
    members_need_no_owner: false,
    bindings: &[
        ("variable_declarator", "name"),
        ("required_parameter", "pattern"),
        ("optional_parameter", "pattern"),
        ("arrow_function", "parameter"),
        ("for_in_statement", "left"),
        ("catch_clause", "parameter"),
    ],
};

const PYTHON: Words = Words {
    functions: &["function_definition"],
    function_values: &[],
    parameters: &["parameters"],
    always_given: &[],
    constants: &["assignment"],
    members_need_no_owner: false,
    bindings: &[
        ("assignment", "left"),
        ("for_statement", "left"),
        ("for_in_clause", "left"),
        ("named_expression", "name"),
        ("parameters", "*"),
        ("lambda_parameters", "*"),
        ("typed_parameter", "*"),
        ("default_parameter", "name"),
        ("typed_default_parameter", "name"),
        ("as_pattern_target", "*"),
    ],
};

impl Lang {
    pub fn of(path: &str) -> Option<Lang> {
        match path.rsplit('.').next()? {
            "cs" => Some(Lang::CSharp),
            "go" => Some(Lang::Go),
            "ts" | "mts" => Some(Lang::TypeScript),
            "tsx" => Some(Lang::Tsx),
            "py" => Some(Lang::Python),
            _ => None,
        }
    }

    pub fn grammar(self) -> Language {
        match self {
            Lang::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
        }
    }

    pub fn words(self) -> &'static Words {
        match self {
            Lang::CSharp => &CSHARP,
            Lang::Go => &GO,
            Lang::TypeScript | Lang::Tsx => &TYPESCRIPT,
            Lang::Python => &PYTHON,
        }
    }

    pub fn family(self) -> Lang {
        if self == Lang::Tsx { Lang::TypeScript } else { self }
    }

    pub fn binds(self, kind: &str, field: &str) -> bool {
        self.words().bindings.iter().any(|&(k, wanted)| k == kind && (wanted == "*" || wanted == field))
    }

    pub fn is_test(path: &str) -> bool {
        let folders = ["tests", "test", "testdata", "fixtures", "__tests__", "e2e"];
        let name = path.rsplit('/').next().unwrap_or(path);
        path.split('/').any(|f| folders.contains(&f))
            || ["_test.", ".test.", ".spec."].iter().any(|mark| name.contains(mark))
            || name.starts_with("test_")
            || name == "conftest.py"
    }

    pub fn is_generated(path: &str, text: &str) -> bool {
        let folders = ["generated", "gen", "node_modules", "vendor"];
        let start: String = text.chars().take(400).collect();
        path.split('/').any(|f| folders.contains(&f))
            || [".g.", ".gen."].iter().any(|mark| path.contains(mark))
            || ["Code generated", "DO NOT EDIT", "<auto-generated"].iter().any(|mark| start.contains(mark))
    }
}

pub fn is_left_out(kind: &str, named: bool) -> bool {
    let marks = ["(", ")", "{", "}", "[", "]", ",", ";", "return", "\n", "=>", ":", ""];
    kind.contains("comment") || (!named && marks.contains(&kind.trim()))
}

pub fn is_transparent(kind: &str) -> bool {
    [
        "parenthesized_expression", "expression_list", "argument", "arrow_expression_clause", "expression_statement",
        "equals_value_clause", "non_null_expression",
    ]
    .contains(&kind)
}

pub fn is_wrapper(kind: &str) -> bool {
    ["block", "statement_block", "statement_list", "return_statement", "arrow_expression_clause"].contains(&kind)
}

pub fn is_code_in_text(kind: &str) -> bool {
    ["interpolation", "template_substitution"].contains(&kind)
}

pub fn is_member(kind: &str) -> bool {
    ["member_access_expression", "selector_expression", "member_expression", "attribute"].contains(&kind)
}

pub fn is_name(kind: &str) -> bool {
    ["identifier", "shorthand_property_identifier_pattern", "implicit_parameter", "this"].contains(&kind)
}

pub fn is_call(kind: &str) -> bool {
    kind.contains("call") || kind.contains("invocation")
}

pub fn is_element(kind: &str) -> bool {
    kind.contains("subscript") || kind == "index_expression"
}

pub fn is_list(kind: &str) -> bool {
    kind.ends_with("list")
}

pub fn is_declared_with_more(kind: &str) -> bool {
    kind.contains("default") || kind.contains("typed")
}

pub fn is_value(kind: &str) -> bool {
    kind.contains("literal")
        || kind.contains("string")
        || ["integer", "float", "number", "true", "false", "none", "nil", "null"].contains(&kind)
}

pub fn is_act(kind: &str) -> bool {
    let acts = [
        "binary", "boolean_operator", "comparison", "conditional_expression", "ternary", "element_access", "subscript",
        "index_expression", "creation", "new_expression", "composite_literal", "is_pattern", "comprehension",
        "generator_expression",
    ];
    is_call(kind) || acts.iter().any(|act| kind.contains(act))
}

pub fn stands_alone(kind: &str) -> bool {
    let bound_to_more = ["parameters", "arguments", "function", "attribute"];
    (kind == "statement_list" || !is_list(kind)) && !bound_to_more.contains(&kind) && !kind.contains("clause")
}
