//! The Function List: the named definitions in a file.
//!
//! Notepad++ shells out to Exuberant Ctags for this. Here the list is computed
//! from the text with the same rule folding uses — a line is a definition when
//! it introduces a name at a nesting level, and the level comes from braces,
//! indentation or tags. That is not a parser, and it does not pretend to be: it
//! is a navigation list, and it is fast, dependency-free and the same on every
//! platform.

/// What a symbol is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Function,
    Class,
    Method,
    Section,
    Heading,
    Variable,
    Other,
}

impl Kind {
    /// The short label the panel shows.
    pub fn label(&self) -> &'static str {
        match self {
            Kind::Function => "fn",
            Kind::Class => "class",
            Kind::Method => "method",
            Kind::Section => "section",
            Kind::Heading => "heading",
            Kind::Variable => "var",
            Kind::Other => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: Kind,
    /// Zero-based line index.
    pub line: usize,
    /// Character column of the name on that line.
    pub col: usize,
    /// Nesting depth, so the panel can indent a child under its parent.
    pub level: u8,
}

/// The definitions in `text`, written for `lang` (the syntax name).
pub fn symbols(text: &str, lang: &str) -> Vec<Symbol> {
    match lang {
        "Python" => python(text),
        "YAML" | "TOML" | "INI" | "Properties" | "Nsis" => ini(text),
        "HTML" | "XML" | "PHP" | "ASP" => html(text),
        "Makefile" => makefile(text),
        "Shell" | "Bash" => shell(text),
        "JavaScript" | "TypeScript" | "JSON" => javascript(text),
        "Plain Text" | "" => Vec::new(),
        _ => braces(text),
    }
}

// ---- shared scanning ------------------------------------------------------

/// The lines of a document, without the trailing newline.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
}

/// The nesting depth at the start of `line`, given the running depth and the
/// braces it contains. A brace inside a string or a comment is not structure.
fn depth_after(depth: i32, line: &str) -> i32 {
    let mut d = depth;
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    for ch in line.chars() {
        if let Some(q) = quote {
            if ch == q && prev != '\\' {
                quote = None;
            }
            prev = ch;
            continue;
        }
        if ch == '/' && prev == '/' {
            break;
        }
        if ch == '"' || ch == '\'' || ch == '`' {
            quote = Some(ch);
        } else if ch == '{' {
            d += 1;
        } else if ch == '}' {
            d -= 1;
        }
        prev = ch;
    }
    d.max(0)
}

/// The identifier that follows `at` in `s`, if any.
fn ident_at(s: &str, at: usize) -> Option<(String, usize)> {
    let bytes: Vec<char> = s.chars().collect();
    let mut i = at;
    while i < bytes.len() && (bytes[i].is_whitespace() || bytes[i] == '*') {
        i += 1;
    }
    let start = i;
    while i < bytes.len() && (bytes[i].is_alphanumeric() || bytes[i] == '_' || bytes[i] == '$') {
        i += 1;
    }
    if i == start {
        return None;
    }
    Some((bytes[start..i].iter().collect(), i))
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The identifier at the start of the trimmed line, and where it ends.
fn leading_ident(trimmed: &str) -> Option<(String, usize)> {
    let mut i = 0;
    let chars: Vec<char> = trimmed.chars().collect();
    while i < chars.len() && is_ident_char(chars[i]) {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    Some((chars[..i].iter().collect(), i))
}

// ---- brace languages ------------------------------------------------------

/// Keywords that introduce a named definition, and the kind they mean.
fn keyword_kind(word: &str) -> Option<Kind> {
    match word {
        "class" | "struct" | "enum" | "union" | "interface" | "trait" | "type" | "namespace"
        | "mod" | "impl" | "record" | "typedef" => Some(Kind::Class),
        "fn" | "function" | "func" | "def" | "sub" | "procedure" | "lambda" => Some(Kind::Function),
        _ => None,
    }
}

fn braces(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            depth = depth_after(depth, line);
            continue;
        }
        let level = depth.min(255) as u8;
        // A definition is only interesting at the top two levels: a nested
        // closure inside a function is noise in a navigation list.
        if level <= 1 {
            if let Some((word, end)) = leading_ident(trimmed) {
                if keyword_kind(&word).is_some() {
                    // `impl Iterator for Foo` names the type after `for`.
                    let rest = &trimmed[end..];
                    let named = if word == "impl" || word == "extension" {
                        impl_target(rest)
                    } else {
                        ident_at(rest, 0).map(|(n, _)| n)
                    };
                    if let Some(name) = named {
                        let col = line.len() - trimmed.len() + end + 1;
                        // A function keyword nested inside a class, impl or
                        // trait is a method.
                        let kind = match keyword_kind(&word) {
                            Some(Kind::Function) if level >= 1 => Kind::Method,
                            Some(k) => k,
                            None => Kind::Other,
                        };
                        out.push(Symbol {
                            name,
                            kind,
                            line: i,
                            col: col.min(1_000_000),
                            level,
                        });
                    }
                } else if let Some(name) = call_definition(trimmed) {
                    let at = trimmed.find(name.as_str()).unwrap_or(0);
                    out.push(Symbol {
                        name,
                        kind: if level == 0 {
                            Kind::Function
                        } else {
                            Kind::Method
                        },
                        line: i,
                        col: line.len() - trimmed.len() + at,
                        level,
                    });
                }
            }
        }
        depth = depth_after(depth, line);
    }
    out
}

/// `impl Iterator for Foo` and `impl Foo` name `Foo`.
fn impl_target(rest: &str) -> Option<String> {
    let mut last = None;
    for word in rest.split_whitespace() {
        let w = word.trim_end_matches(|c: char| !is_ident_char(c));
        if w.is_empty() {
            continue;
        }
        if w == "for" {
            last = None;
            continue;
        }
        last = Some(w.to_string());
    }
    last.filter(|s| s.starts_with(char::is_alphabetic))
}

/// A C-style definition: `type name(args` with a `{` on this line or the next,
/// and no leading keyword. `int main() {`, `void helper(void)`, `Foo::Foo()`.
fn call_definition(trimmed: &str) -> Option<String> {
    let open = trimmed.find('(')?;
    let head = trimmed[..open].trim_end();
    // The name is the last identifier before the `(`.
    let chars: Vec<char> = head.chars().collect();
    let mut end = chars.len();
    while end > 0 && !is_ident_char(chars[end - 1]) {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_ident_char(chars[start - 1]) {
        start -= 1;
    }
    if start == end {
        return None;
    }
    let name: String = chars[start..end].iter().collect();
    // Something must precede the name (a return type), so a bare call
    // `printf(x);` is not a definition.
    let before: String = chars[..start].iter().collect();
    let before = before.trim_end_matches('*').trim();
    if before.is_empty() {
        return None;
    }
    // Control keywords and calls ending in a semicolon are not definitions.
    if matches!(
        name.as_str(),
        "if" | "for" | "while" | "switch" | "return" | "catch" | "do" | "else" | "sizeof"
    ) {
        return None;
    }
    if trimmed.trim_end().ends_with(';') && !trimmed.contains('{') {
        return None;
    }
    if !trimmed[open..].contains('{') && !trimmed.trim_end().ends_with('{') {
        return None;
    }
    Some(name)
}

// ---- python ---------------------------------------------------------------

fn python(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim_start();
        let indent = (line.len() - trimmed.len()) / 4;
        let Some((word, end)) = leading_ident(trimmed) else {
            continue;
        };
        if word != "def" && word != "class" && word != "async" {
            continue;
        }
        let mut rest = &trimmed[end..];
        if word == "async" {
            let r = rest.trim_start();
            let Some((w2, e2)) = leading_ident(r) else {
                continue;
            };
            if w2 != "def" {
                continue;
            }
            rest = &r[e2..];
        }
        let Some(name) = ident_at(rest, 0).map(|(n, _)| n) else {
            continue;
        };
        out.push(Symbol {
            name,
            kind: if word == "class" {
                Kind::Class
            } else {
                Kind::Function
            },
            line: i,
            col: line.len() - trimmed.len(),
            level: indent.min(255) as u8,
        });
    }
    out
}

// ---- ini / properties -----------------------------------------------------

fn ini(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let name = rest[..end].trim();
                if !name.is_empty() {
                    out.push(Symbol {
                        name: name.to_string(),
                        kind: Kind::Section,
                        line: i,
                        col: line.len() - trimmed.len(),
                        level: 0,
                    });
                }
            }
            continue;
        }
        // A top-level `key = value` is a named entry.
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some(eq) = trimmed.find('=') {
            let key = trimmed[..eq].trim();
            if !key.is_empty() && !key.contains(' ') && !key.contains('[') {
                out.push(Symbol {
                    name: key.to_string(),
                    kind: Kind::Variable,
                    line: i,
                    col: line.len() - trimmed.len(),
                    level: 0,
                });
            }
        }
    }
    out
}

// ---- html -----------------------------------------------------------------

fn html(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim();
        // Headings are the navigation structure of a document.
        for h in 1..=6 {
            let open = format!("<h{h}");
            if let Some(rest) = trimmed.strip_prefix(&open) {
                if !rest.starts_with(' ') && !rest.starts_with('>') {
                    continue;
                }
                let body = rest.split('>').nth(1).unwrap_or("");
                let text_of = body.split('<').next().unwrap_or("").trim();
                let name = if text_of.is_empty() {
                    format!("h{h}")
                } else {
                    text_of.chars().take(60).collect()
                };
                out.push(Symbol {
                    name,
                    kind: Kind::Heading,
                    line: i,
                    col: line.len() - trimmed.len(),
                    level: (h - 1).min(255) as u8,
                });
                break;
            }
        }
        // An element with an id is a named anchor.
        if let Some(id) = trimmed
            .find("id=\"")
            .map(|k| &trimmed[k + 4..])
            .and_then(|r| r.split('"').next())
        {
            if !id.is_empty() {
                out.push(Symbol {
                    name: format!("#{id}"),
                    kind: Kind::Section,
                    line: i,
                    col: line.len() - trimmed.len(),
                    level: 0,
                });
            }
        }
    }
    out
}

// ---- makefile / shell -----------------------------------------------------

fn makefile(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for (i, line) in lines(text).enumerate() {
        if line.starts_with('\t') || line.starts_with('#') {
            continue;
        }
        let trimmed = line.trim();
        // `target: prerequisites`. The colon can be followed by `=` (`CC:=gcc`
        // is a variable, not a rule) and a pattern rule starts with `%` or `.`.
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        if trimmed[colon..].starts_with("::") || trimmed[colon + 1..].starts_with('=') {
            continue;
        }
        let target = trimmed[..colon].trim();
        if !target.is_empty()
            && !target.contains(' ')
            && !target.contains('=')
            && !target.starts_with('.')
            && !target.starts_with('$')
        {
            out.push(Symbol {
                name: target.to_string(),
                kind: Kind::Section,
                line: i,
                col: 0,
                level: 0,
            });
        }
    }
    out
}

fn shell(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim();
        // `name() {` and `function name {`.
        if let Some(rest) = trimmed.strip_prefix("function ") {
            if let Some((name, _)) = ident_at(rest.trim_start(), 0) {
                out.push(Symbol {
                    name,
                    kind: Kind::Function,
                    line: i,
                    col: 0,
                    level: 0,
                });
                continue;
            }
        }
        if let Some(open) = trimmed.find("()") {
            let name = trimmed[..open].trim();
            if !name.is_empty() && name.chars().all(is_ident_char) && trimmed[open..].contains('{')
            {
                out.push(Symbol {
                    name: name.to_string(),
                    kind: Kind::Function,
                    line: i,
                    col: 0,
                    level: 0,
                });
            }
        }
    }
    out
}

// ---- javascript -----------------------------------------------------------

fn javascript(text: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (i, line) in lines(text).enumerate() {
        let trimmed = line.trim_start();
        let level = depth.min(255) as u8;
        let Some((word, end)) = leading_ident(trimmed) else {
            depth = depth_after(depth, line);
            continue;
        };
        match word.as_str() {
            "function" | "class" => {
                let rest = &trimmed[end..];
                if let Some(name) = ident_at(rest, 0).map(|(n, _)| n) {
                    out.push(Symbol {
                        name,
                        kind: if word == "class" {
                            Kind::Class
                        } else {
                            Kind::Function
                        },
                        line: i,
                        col: line.len() - trimmed.len(),
                        level,
                    });
                }
            }
            "const" | "let" | "var" => {
                // `const name = (...) => {` or `const name = function`.
                let rest = &trimmed[end..];
                if let Some((name, _)) = ident_at(rest, 0) {
                    let tail = rest.split(name.as_str()).nth(1).unwrap_or("");
                    if tail.contains("=>") || tail.contains("function") {
                        out.push(Symbol {
                            name,
                            kind: Kind::Function,
                            line: i,
                            col: line.len() - trimmed.len(),
                            level,
                        });
                    }
                }
            }
            _ => {
                // A method shorthand at depth 1: `name(args) {`.
                if level >= 1 && trimmed.contains('(') && trimmed.contains('{') {
                    if let Some(name) = ident_at(trimmed, 0).map(|(n, _)| n) {
                        if !matches!(
                            name.as_str(),
                            "if" | "for" | "while" | "switch" | "return" | "catch" | "else"
                        ) {
                            out.push(Symbol {
                                name,
                                kind: Kind::Method,
                                line: i,
                                col: line.len() - trimmed.len(),
                                level,
                            });
                        }
                    }
                }
            }
        }
        depth = depth_after(depth, line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str, lang: &str) -> Vec<String> {
        symbols(text, lang).into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn c_definitions_are_listed_with_their_kind() {
        let src = "int main() {\n    int a = 1;\n}\n\nvoid helper(void) {\n}\n";
        let s = symbols(src, "C");
        let got: Vec<(String, Kind)> = s.iter().map(|x| (x.name.clone(), x.kind)).collect();
        assert_eq!(
            got,
            vec![
                ("main".into(), Kind::Function),
                ("helper".into(), Kind::Function)
            ]
        );
        assert_eq!(s[0].line, 0);
        assert_eq!(s[1].line, 4);
    }

    #[test]
    fn a_call_is_not_a_definition() {
        let src = "int main() {\n    printf(\"hi\");\n    return 0;\n}\n";
        assert_eq!(names(src, "C"), vec!["main"]);
    }

    #[test]
    fn a_declaration_ending_in_a_semicolon_is_not_a_definition() {
        let src = "void helper(void);\nint x = 1;\nint real() {\n}\n";
        assert_eq!(names(src, "C"), vec!["real"]);
    }

    #[test]
    fn control_keywords_are_not_definitions() {
        let src =
            "int f() {\n    if (x) {\n    }\n    for (i) {\n    }\n    while (y) {\n    }\n}\n";
        assert_eq!(names(src, "C"), vec!["f"]);
    }

    #[test]
    fn rust_items_are_listed_including_impl_targets() {
        let src = "struct Point {\n    x: i32,\n}\n\nimpl Point {\n    fn zero() -> Self {\n        Self { x: 0 }\n    }\n}\n\ntrait Shape {\n    fn area(&self) -> f64;\n}\n\nfn main() {\n}\n";
        let s = symbols(src, "Rust");
        let got: Vec<(String, Kind, u8)> = s
            .iter()
            .map(|x| (x.name.clone(), x.kind, x.level))
            .collect();
        // Methods inside an impl or trait are listed and indented under their
        // parent, as Notepad++'s Function List shows them.
        assert_eq!(
            got,
            vec![
                ("Point".into(), Kind::Class, 0),
                ("Point".into(), Kind::Class, 0),
                ("zero".into(), Kind::Method, 1),
                ("Shape".into(), Kind::Class, 0),
                ("area".into(), Kind::Method, 1),
                ("main".into(), Kind::Function, 0),
            ]
        );
    }

    #[test]
    fn classes_and_namespaces_are_listed() {
        let src = "namespace App {\nclass Widget {\n}\n}\n";
        let s = symbols(src, "C++");
        assert_eq!(
            s.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["App", "Widget"]
        );
    }

    #[test]
    fn python_nests_by_indentation() {
        let src = "class Box:\n    def open(self):\n        pass\n\ndef helper():\n    pass\n";
        let s = symbols(src, "Python");
        let got: Vec<(String, Kind, u8)> = s
            .iter()
            .map(|x| (x.name.clone(), x.kind, x.level))
            .collect();
        assert_eq!(
            got,
            vec![
                ("Box".into(), Kind::Class, 0),
                ("open".into(), Kind::Function, 1),
                ("helper".into(), Kind::Function, 0),
            ]
        );
    }

    #[test]
    fn an_async_def_is_a_function() {
        let src = "async def fetch():\n    pass\n";
        assert_eq!(names(src, "Python"), vec!["fetch"]);
    }

    #[test]
    fn ini_sections_and_keys_are_listed() {
        let src = "; a comment\n[general]\ntheme = dark\n[files]\npath = /tmp\n";
        let s = symbols(src, "INI");
        let got: Vec<(String, Kind)> = s.iter().map(|x| (x.name.clone(), x.kind)).collect();
        assert_eq!(
            got,
            vec![
                ("general".into(), Kind::Section),
                ("theme".into(), Kind::Variable),
                ("files".into(), Kind::Section),
                ("path".into(), Kind::Variable),
            ]
        );
    }

    #[test]
    fn html_headings_are_listed_in_order_with_their_text() {
        let src = "<h1>Chapter One</h1>\n<p>text</p>\n<h2>Section A</h2>\n";
        let s = symbols(src, "HTML");
        let got: Vec<(String, u8)> = s.iter().map(|x| (x.name.clone(), x.level)).collect();
        assert_eq!(
            got,
            vec![("Chapter One".into(), 0), ("Section A".into(), 1)]
        );
    }

    #[test]
    fn an_html_id_is_a_named_anchor() {
        let src = "<div id=\"main\">\n  <p>x</p>\n</div>\n";
        assert_eq!(names(src, "HTML"), vec!["#main"]);
    }

    #[test]
    fn makefile_targets_are_listed_and_recipes_are_not() {
        let src = "all: build\n\tcc -o a\n\nbuild:\n\tmkdir out\n.PHONY: all\n";
        assert_eq!(names(src, "Makefile"), vec!["all", "build"]);
    }

    #[test]
    fn shell_functions_are_listed() {
        let src = "setup() {\n  echo hi\n}\nfunction teardown {\n  echo bye\n}\n";
        assert_eq!(names(src, "Shell"), vec!["setup", "teardown"]);
    }

    #[test]
    fn javascript_functions_classes_and_arrow_constants() {
        let src = "function greet() {\n}\n\nclass App {\n}\n\nconst add = (a, b) => a + b;\n";
        let s = symbols(src, "JavaScript");
        assert_eq!(
            s.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            vec!["greet", "App", "add"]
        );
    }

    #[test]
    fn plain_text_lists_nothing() {
        assert!(symbols("int main() {\n}\n", "Plain Text").is_empty());
    }

    #[test]
    fn a_brace_inside_a_string_does_not_nest_the_list() {
        let src = "const s = \"{\";\nfunction real() {\n}\n";
        let s = symbols(src, "JavaScript");
        assert_eq!(s[0].name, "real");
        assert_eq!(s[0].level, 0, "the string brace did not open a level");
    }

    #[test]
    fn the_line_and_column_point_at_the_definition() {
        let src = "line\nint main() {\n";
        let s = symbols(src, "C");
        assert_eq!(s[0].line, 1);
        assert_eq!(s[0].col, 4, "the name starts under `main`");
    }
}
