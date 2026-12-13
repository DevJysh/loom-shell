//! Pure-Rust expression evaluator and unit converter for the Loom Launcher calculator mode.

/// Formats an evaluated calculator result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcResult {
    /// Human-readable primary result string.
    pub formatted: String,
    /// Optional secondary representation (e.g., hex/binary or unit note).
    pub secondary: Option<String>,
}

/// Evaluates an arithmetic expression or unit conversion (`10 km to mi`, `sqrt(144) + 2`, etc.).
#[must_use]
pub fn evaluate(raw: &str) -> Option<CalcResult> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(conv) = try_unit_conversion(trimmed) {
        return Some(conv);
    }

    let tokens = tokenize(trimmed)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() || !val.is_finite() {
        return None;
    }

    let formatted = format_number(val);
    let secondary = integer_radices(val);

    Some(CalcResult {
        formatted,
        secondary,
    })
}

fn format_number(val: f64) -> String {
    if val.fract().abs() < 1e-10 && val.abs() < 1e15 {
        #[allow(clippy::cast_possible_truncation)]
        return format!("{}", val.round() as i64);
    }
    let s = format!("{val:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn integer_radices(val: f64) -> Option<String> {
    if val.fract().abs() < 1e-10 && (0.0..=f64::from(u32::MAX)).contains(&val) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let int_val = val.round() as u64;
        if int_val >= 10 {
            return Some(format!("0x{int_val:X}  ·  0b{int_val:b}"));
        }
    }
    None
}

fn try_unit_conversion(input: &str) -> Option<CalcResult> {
    let lower = input.to_ascii_lowercase();
    let (lhs, rhs) = lower
        .split_once(" to ")
        .or_else(|| lower.split_once(" in "))?;
    let mut lhs_parts = lhs.split_whitespace();
    let num: f64 = lhs_parts.next()?.parse().ok()?;
    let from = lhs_parts.next()?;
    let to = rhs.split_whitespace().next()?;

    let (converted, unit_label) = match (from, to) {
        ("c" | "degc" | "celsius", "f" | "degf" | "fahrenheit") => (num * 9.0 / 5.0 + 32.0, "°F"),
        ("f" | "degf" | "fahrenheit", "c" | "degc" | "celsius") => ((num - 32.0) * 5.0 / 9.0, "°C"),
        ("c" | "celsius", "k" | "kelvin") => (num + 273.15, "K"),
        ("k" | "kelvin", "c" | "celsius") => (num - 273.15, "°C"),
        ("km", "mi" | "miles") => (num * 0.621_371_19, "mi"),
        ("mi" | "miles", "km") => (num * 1.609_344, "km"),
        ("m", "ft") => (num * 3.280_839_9, "ft"),
        ("ft", "m") => (num * 0.3048, "m"),
        ("kg", "lb" | "lbs") => (num * 2.204_622_6, "lb"),
        ("lb" | "lbs", "kg") => (num * 0.453_592_37, "kg"),
        ("gb", "mb") => (num * 1024.0, "MiB"),
        ("mb", "gb") => (num / 1024.0, "GiB"),
        ("px", "rem") => (num / 16.0, "rem"),
        ("rem", "px") => (num * 16.0, "px"),
        _ => return None,
    };

    Some(CalcResult {
        formatted: format!("{} {unit_label}", format_number(converted)),
        secondary: Some(format!("{num} {from} → {unit_label}")),
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            if bytes[start..].starts_with(b"0x") || bytes[start..].starts_with(b"0X") {
                i += 2;
                let hex_start = i;
                while i < bytes.len() && (bytes[i] as char).is_ascii_hexdigit() {
                    i += 1;
                }
                let val = u64::from_str_radix(&input[hex_start..i], 16).ok()?;
                #[allow(clippy::cast_precision_loss)]
                out.push(Token::Num(val as f64));
                continue;
            }
            while i < bytes.len() && ((bytes[i] as char).is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num: f64 = input[start..i].parse().ok()?;
            out.push(Token::Num(num));
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i] as char).is_ascii_alphanumeric() {
                i += 1;
            }
            out.push(Token::Ident(input[start..i].to_ascii_lowercase()));
            continue;
        }
        let tok = match ch {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            _ => return None,
        };
        out.push(tok);
        i += 1;
    }

    Some(out)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos)?.clone();
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                self.parse_unary().map(|v| -v)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Num(n) => Some(n),
            Token::LParen => {
                let inner = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                Some(inner)
            }
            Token::Ident(name) => {
                if !matches!(self.peek(), Some(Token::LParen)) {
                    return match name.as_str() {
                        "pi" => Some(std::f64::consts::PI),
                        "e" => Some(std::f64::consts::E),
                        _ => None,
                    };
                }
                self.next();
                let arg = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                match name.as_str() {
                    "sqrt" => (arg >= 0.0).then(|| arg.sqrt()),
                    "abs" => Some(arg.abs()),
                    "sin" => Some(arg.sin()),
                    "cos" => Some(arg.cos()),
                    "tan" => Some(arg.tan()),
                    "ln" => (arg > 0.0).then(|| arg.ln()),
                    "log" => (arg > 0.0).then(|| arg.log10()),
                    "round" => Some(arg.round()),
                    "floor" => Some(arg.floor()),
                    "ceil" => Some(arg.ceil()),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn evaluates_arithmetic_functions_and_units() {
        let res = evaluate("sqrt(144) + 2^3").expect("calc");
        assert_eq!(res.formatted, "20");
        assert!(res.secondary.unwrap_or_default().contains("0x14"));

        let temp = evaluate("100 c to f").expect("temp conversion");
        assert_eq!(temp.formatted, "212 °F");

        assert!(evaluate("1 / 0").is_none());
    }
}
