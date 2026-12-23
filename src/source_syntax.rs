//! Ordered, application-independent source declarations.
use crate::rune_ast::{SourceSection, SourceStatement};

pub(crate) fn sections(
    input: &str,
    source_file: Option<String>,
) -> Result<Vec<SourceSection>, String> {
    let mut result: Vec<SourceSection> = Vec::new();
    let mut parse_bodies: Vec<String> = Vec::new();
    let mut raw_block = false;
    for line in input.lines() {
        if let Some(header) = line.strip_prefix('@') {
            result.push(SourceSection {
                path: header
                    .split('/')
                    .map(|part| part.trim().to_string())
                    .collect(),
                body: String::new(),
                statements: Vec::new(),
                source_file: source_file.clone(),
            });
            parse_bodies.push(String::new());
            raw_block = false;
        } else if let Some(section) = result.last_mut() {
            section.body.push_str(line);
            section.body.push('\n');
            let body = parse_bodies
                .last_mut()
                .expect("section has a corresponding source body");
            if line.trim_end().is_empty() {
                raw_block = false;
            } else if !raw_block {
                body.push_str(line);
                if !line.starts_with('#') && line.trim_end().ends_with('>') {
                    raw_block = true;
                }
            }
            body.push('\n');
        }
    }
    for (section, body) in result.iter_mut().zip(parse_bodies) {
        let mut parser = Parser {
            chars: body.chars().collect(),
            pos: 0,
            unclosed_block: false,
        };
        section.statements = parser.parse(false);
        if parser.unclosed_block {
            return Err(format!("@{}: unclosed block", section.path.join("/")));
        }
    }
    Ok(result)
}

#[cfg(test)]
fn statements(input: &str) -> Vec<SourceStatement> {
    Parser {
        chars: input.chars().collect(),
        pos: 0,
        unclosed_block: false,
    }
    .parse(false)
}

pub(crate) fn validate_arrows(statements: &[SourceStatement]) -> Result<(), &'static str> {
    for statement in statements {
        match statement {
            SourceStatement::Block { body, .. } => validate_arrows(body)?,
            SourceStatement::Arrow { left, right } => {
                if right.trim().is_empty()
                    || matches!(left.as_ref(), SourceStatement::Text(text) if text.trim().is_empty())
                {
                    return Err("'<-' requires both left and right operands");
                }
                validate_arrows(std::slice::from_ref(left.as_ref()))?;
            }
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn is_arrow_declaration(input: &str) -> bool {
    let mut parser = Parser {
        chars: input.chars().collect(),
        pos: 0,
        unclosed_block: false,
    };
    matches!(
        parser.parse(false).as_slice(),
        [SourceStatement::Arrow { .. }]
    )
}

fn leading_assignment(prefix: &str) -> bool {
    let prefix = prefix.trim();
    !prefix.is_empty() && !prefix.chars().any(char::is_whitespace)
}

fn block_header(header: &str) -> bool {
    let trimmed = header.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.ends_with('=') {
        return false;
    }
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0usize;
    for (index, ch) in header.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote.is_some() && ch == '\\' {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => return false,
            '=' if depth == 0 && leading_assignment(&header[..index]) => return false,
            _ => {}
        }
    }
    true
}

pub(crate) fn block_opening(line: &str) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0usize;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if quote.is_some() && ch == '\\' {
            escaped = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => {
                if depth == 0
                    && line[..index]
                        .chars()
                        .last()
                        .is_some_and(char::is_whitespace)
                    && block_header(&line[..index])
                {
                    return Some(index);
                }
                depth += 1;
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    unclosed_block: bool,
}

impl Parser {
    fn parse(&mut self, nested: bool) -> Vec<SourceStatement> {
        let mut out = Vec::new();
        loop {
            while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
                self.pos += 1;
            }
            if self.pos >= self.chars.len() {
                if nested {
                    self.unclosed_block = true;
                }
                break;
            }
            if nested && self.chars[self.pos] == '}' {
                self.pos += 1;
                break;
            }
            if self.chars[self.pos] == '#' {
                let start = self.pos;
                while self.chars.get(self.pos).is_some_and(|c| *c != '\n') {
                    self.pos += 1;
                }
                out.push(SourceStatement::Text(
                    self.chars[start..self.pos].iter().collect(),
                ));
                continue;
            }
            let start = self.pos;
            let mut quote = None;
            let mut escape = false;
            let mut parens = 0i32;
            let mut brackets = 0i32;
            let mut assignment = false;
            let mut arrow = None;
            let mut consumed_block = false;
            while let Some(&c) = self.chars.get(self.pos) {
                if escape {
                    escape = false;
                    self.pos += 1;
                    continue;
                }
                if quote.is_some() && c == '\\' {
                    escape = true;
                    self.pos += 1;
                    continue;
                }
                if let Some(q) = quote {
                    if c == q {
                        quote = None;
                    }
                    self.pos += 1;
                    continue;
                }

                if c == '"' || c == '\'' {
                    quote = Some(c);
                    self.pos += 1;
                    continue;
                }
                match c {
                    '(' => parens += 1,
                    ')' => parens -= 1,
                    '[' => brackets += 1,
                    ']' => brackets -= 1,
                    '=' if parens == 0 && brackets == 0 && !assignment => {
                        let prefix: String = self.chars[start..self.pos].iter().collect();
                        assignment = leading_assignment(&prefix);
                    }
                    '<' if parens == 0
                        && brackets == 0
                        && !assignment
                        && self.chars.get(self.pos + 1) == Some(&'-')
                        && self.chars.get(self.pos + 2) != Some(&'>') =>
                    {
                        arrow = Some(self.pos - start);
                    }
                    '{' if parens == 0 && brackets == 0 && !assignment => {
                        let header: String = self.chars[start..self.pos].iter().collect();
                        let header = header.trim();
                        if self.pos > start
                            && self.chars[self.pos - 1].is_whitespace()
                            && block_header(header)
                        {
                            self.pos += 1;
                            let body = self.parse(true);
                            let mut node = SourceStatement::Block {
                                name: header.into(),
                                body,
                            };
                            let after = self.pos;
                            while self
                                .chars
                                .get(self.pos)
                                .is_some_and(|c| *c == ' ' || *c == '\t')
                            {
                                self.pos += 1;
                            }
                            if self.chars.get(self.pos) == Some(&'<')
                                && self.chars.get(self.pos + 1) == Some(&'-')
                            {
                                self.pos += 2;
                                let right_start = self.pos;
                                while self
                                    .chars
                                    .get(self.pos)
                                    .is_some_and(|c| *c != '\n' && *c != '}')
                                {
                                    self.pos += 1;
                                }
                                let right = self.chars[right_start..self.pos]
                                    .iter()
                                    .collect::<String>()
                                    .trim()
                                    .to_string();
                                node = SourceStatement::Arrow {
                                    left: Box::new(node),
                                    right,
                                };
                            } else {
                                self.pos = after;
                            }
                            out.push(node);
                            consumed_block = true;
                            break;
                        }
                        self.skip_braces();
                        continue;
                    }
                    '{' if assignment => {
                        self.skip_braces();
                        continue;
                    }
                    '\n' if parens <= 0 && brackets <= 0 => break,
                    '}' if nested && parens <= 0 && brackets <= 0 => break,
                    _ => {}
                }
                self.pos += 1;
            }
            if self.pos == start {
                self.pos += 1;
                continue;
            }
            let raw = self.chars[start..self.pos].iter().collect::<String>();
            // A block was already appended above.
            if consumed_block {
                continue;
            }
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            if let Some(index) = arrow {
                let left: String = self.chars[start..start + index].iter().collect();
                let right: String = self.chars[start + index + 2..self.pos].iter().collect();
                out.push(SourceStatement::Arrow {
                    left: Box::new(SourceStatement::Text(left.trim().into())),
                    right: right.trim().into(),
                });
            } else if assignment {
                let (name, value) = raw.split_once('=').unwrap();
                out.push(SourceStatement::Assignment {
                    name: name.trim().into(),
                    value: value.trim().into(),
                });
            } else {
                out.push(SourceStatement::Text(raw.into()));
            }
        }
        out
    }

    fn skip_braces(&mut self) {
        let mut depth = 1;
        self.pos += 1;
        let mut quote = None;
        let mut escaped = false;
        while let Some(&ch) = self.chars.get(self.pos) {
            self.pos += 1;
            if escaped {
                escaped = false;
                continue;
            }
            if quote.is_some() && ch == '\\' {
                escaped = true;
                continue;
            }
            if let Some(q) = quote {
                if ch == q {
                    quote = None;
                }
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_order_nested_blocks_arrows_and_literal_values() {
        let nodes = statements("Group {\n Item { text = \"<-\" }\n Item { data = {a: {b: 1}} } <- item in items\n}\nanswer <- stdio\nnote = \"left <- right\"\n");
        let SourceStatement::Block { name, body } = &nodes[0] else {
            panic!("expected block")
        };
        assert_eq!(name, "Group");
        assert_eq!(body.len(), 2);
        assert!(
            matches!(&body[0], SourceStatement::Block { name, body } if name == "Item" && matches!(&body[0], SourceStatement::Assignment { name, value } if name == "text" && value == "\"<-\""))
        );
        assert!(
            matches!(&body[1], SourceStatement::Arrow { left, right } if right == "item in items" && matches!(left.as_ref(), SourceStatement::Block { name, body } if name == "Item" && matches!(&body[0], SourceStatement::Assignment { value, .. } if value == "{a: {b: 1}}")))
        );
        assert!(
            matches!(&nodes[1], SourceStatement::Arrow { left, right } if matches!(left.as_ref(), SourceStatement::Text(name) if name == "answer") && right == "stdio")
        );
        assert!(
            matches!(&nodes[2], SourceStatement::Assignment { name, value } if name == "note" && value == "\"left <- right\"")
        );
    }

    #[test]
    fn preserves_unicode_and_comments_without_interpreting_arrows() {
        let nodes = statements("# <- comment\nréponse <- source\n");
        assert!(matches!(&nodes[0], SourceStatement::Text(text) if text == "# <- comment"));
        assert!(
            matches!(&nodes[1], SourceStatement::Arrow { left, right } if matches!(left.as_ref(), SourceStatement::Text(name) if name == "réponse") && right == "source")
        );
    }

    #[test]
    fn rejects_arrows_without_operands_and_preserves_two_way_binding() {
        assert!(validate_arrows(&statements("answer <-\n")).is_err());
        assert!(validate_arrows(&statements("<- source\n")).is_err());
        assert!(validate_arrows(&statements("Group { Item { } <- }\n")).is_err());
        assert_eq!(
            statements(".active <-> tab\n"),
            vec![SourceStatement::Text(".active <-> tab".into())]
        );
    }

    #[test]
    fn interpolation_in_block_headers_does_not_close_the_parent() {
        let nodes = statements(
            "Root {\n div .item-{status} { text = status }\n p { text = \"next\" }\n}\n",
        );
        assert!(
            matches!(&nodes[0], SourceStatement::Block { body, .. } if body.len() == 2 && matches!(&body[0], SourceStatement::Block { name, .. } if name == "div .item-{status}") && matches!(&body[1], SourceStatement::Block { name, .. } if name == "p"))
        );
    }

    #[test]
    fn block_headers_preserve_attributes_without_changing_assignments() {
        let source = "@Example\nGroup role=\"list\" data-id={group.id} {\n Item title=\"a: {name}\" { text = name } <- items\n}\nsettings = {\"color\": \"red\"}\nother= {value: 1}\n";
        let doc = crate::rune_parser::parse_rune(source).unwrap();
        let nodes = &doc.declarations[0].statements;
        let SourceStatement::Block { name, body } = &nodes[0] else {
            panic!("expected block: {nodes:?}")
        };
        assert_eq!(name, "Group role=\"list\" data-id={group.id}");
        assert!(
            matches!(&body[0], SourceStatement::Arrow { left, right } if right == "items" && matches!(left.as_ref(), SourceStatement::Block { name, .. } if name == "Item title=\"a: {name}\""))
        );
        assert!(
            matches!(&nodes[1], SourceStatement::Assignment { name, value } if name == "settings" && value == "{\"color\": \"red\"}")
        );
        assert!(
            matches!(&nodes[2], SourceStatement::Assignment { name, value } if name == "other" && value == "{value: 1}")
        );
        assert!(doc.sections[0].kv.contains_key("settings"));
        assert!(doc.sections[0].kv.contains_key("other"));
    }

    #[test]
    fn block_header_assignment_spacing_and_interpolation_are_preserved() {
        for header in [
            "Item title=\"hello\"",
            "Item title = \"hello\"",
            "Item value={data}",
            "Item value = {data}",
            "Item title=\"x: {value}\"",
        ] {
            let source = format!("{header} {{ text = \"ok\" }}");
            let nodes = statements(&source);
            assert!(
                matches!(&nodes[..], [SourceStatement::Block { name, .. }] if name == header),
                "{source}: {nodes:?}"
            );
            assert_eq!(block_opening(&source), Some(header.len() + 1), "{source}");
        }
        for line in ["value = {data}", "value={data}", "value = {\"x\": 1}"] {
            assert_eq!(block_opening(line), None, "{line}");
        }
    }

    #[test]
    fn document_parser_retains_generic_declarations_and_rejects_bad_arrows() {
        let doc = crate::rune_parser::parse_rune("@Example\nGroup {\n Item { label = \"First\" }\n Item { label = it.label } <- item in items\n}\nanswer <- stdio\n").unwrap();
        let declarations = &doc.declarations[0].statements;
        assert!(
            matches!(&declarations[0], SourceStatement::Block { name, body } if name == "Group" && body.len() == 2)
        );
        assert!(
            matches!(&declarations[1], SourceStatement::Arrow { right, .. } if right == "stdio")
        );
        assert!(crate::rune_parser::parse_rune("@Example\nanswer <-\n").is_err());
        assert!(crate::rune_parser::parse_rune("@Example\nGroup {\n Item { }\n").is_err());
        assert!(crate::rune_parser::parse_rune("@Example\ndiv .item {\n Item { }\n").is_err());
    }

    #[test]
    fn raw_multiline_values_are_not_interpreted_as_declarations() {
        let doc = crate::rune_parser::parse_rune(
            "@Example\ncontent >\narrow <-\nUnclosed {\nquoted \"\n   \nnext = fine\n",
        )
        .unwrap();
        let section = &doc.sections[0];
        assert_eq!(
            section.kv["content"].as_str(),
            Some("arrow <-\nUnclosed {\nquoted \"")
        );
        assert_eq!(section.kv["next"].as_str(), Some("fine"));
        assert!(!doc.declarations[0]
            .statements
            .iter()
            .any(|statement| matches!(
                statement,
                SourceStatement::Arrow { .. } | SourceStatement::Block { .. }
            )));
        assert!(doc.declarations[0].body.contains("arrow <-\nUnclosed {"));
    }

    #[test]
    fn legacy_map_keeps_inline_and_closing_line_properties() {
        use crate::rune_ast::Value;
        let doc = crate::rune_parser::parse_rune(
            "@Example\nFirst { first = one\n # a comment with }\n second = \"two }\" }\nSecond { value = three }\nThird{\n value = four\n}\n",
        ).unwrap();
        let Value::Map(first) = &doc.sections[0].kv["First"] else {
            panic!("expected map")
        };
        assert_eq!(first["first"].as_str(), Some("one"));
        assert_eq!(first["second"].as_str(), Some("two }"));
        let Value::Map(second) = &doc.sections[0].kv["Second"] else {
            panic!("expected map")
        };
        assert_eq!(second["value"].as_str(), Some("three"));
        let Value::Map(third) = &doc.sections[0].kv["Third"] else {
            panic!("expected map")
        };
        assert_eq!(third["value"].as_str(), Some("four"));
    }

    #[test]
    fn unrecognized_lines_are_reported() {
        let error = crate::rune_parser::parse_rune("@Example\nthis is invalid\n").unwrap_err();
        assert!(error
            .to_string()
            .contains("Unrecognized line: this is invalid"));
    }
}
