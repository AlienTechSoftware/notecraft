//! The inline calculator (issue #1077): `2+3=` followed by a space or Enter gives `2+3=5`.
//!
//! This module only does the arithmetic. It reads the words before an `=`, finds the
//! expression that ends there, works it out and writes the answer as text. The editor
//! decides when to ask (a space or Enter just after the `=`) and where the answer goes.
//!
//! What it reads:
//!
//! - numbers such as `12`, `3.5` and `.5`;
//! - `+ - * / ^`, with the signs `U+00D7` (times), `U+00F7` (divide) and `U+2212` (minus) as
//!   other ways to write them,
//!   parentheses, and a postfix `%` that divides by 100 (`50%` is 0.5, `100+10%` is 100.1);
//! - `sqrt sin cos tan log ln abs round`, each with its argument in parentheses;
//! - the constants `pi` and `e`.
//!
//! `^` binds tighter than a leading minus and groups from the right, so `-2^2` is -4 and
//! `2^3^2` is 512. `log` is base 10, `ln` is natural, and the trigonometry is in radians.
//!
//! What it leaves alone: a plain number (`42=`), anything it cannot read, and anything with
//! no finite answer at any step (division by zero, `sqrt(-1)`, an overflow), even when that
//! step is inside a longer sum (`1/0 + 2+3=`, `(1/0)^0=`). For those it gives `None`, and the
//! editor inserts nothing. A sum longer than [`MAX_EXPRESSION_CHARS`] is left alone too; only
//! its end is never worked out on its own.
//!
//! The answer has at most 10 significant digits, with no trailing zeros and never `-0`.
//! Numbers from 1e15 up, or below 1e-6, are written with an exponent (`1.2676506e30`).

/// The longest expression the calculator looks back over, in characters. A line can be long;
/// the sum at its end never is.
pub const MAX_EXPRESSION_CHARS: usize = 200;

/// How deep parentheses, functions and signs may nest before the calculator gives up.
const MAX_DEPTH: usize = 64;

/// Significant digits in an answer.
const DIGITS: usize = 10;

/// The answer to put after the `=` that ends `before`, or `None` when there is nothing to
/// work out. `before` is the line up to and including that `=`.
///
/// The expression is the longest run of maths just before the `=` that reads as one: in
/// `Lunch 12+8=` it is `12+8`, so the answer is `20`. It starts at the beginning of the line
/// or after a character that cannot run into it, so the `e` at the end of `side` is never
/// taken for the constant.
pub fn result_before(before: &str) -> Option<String> {
    let body = before.strip_suffix('=')?;
    let chars: Vec<char> = body.chars().collect();
    let from = chars.len().saturating_sub(MAX_EXPRESSION_CHARS);
    for start in from..chars.len() {
        if !starts_expression(&chars, start) {
            continue;
        }
        let text: String = chars[start..].iter().collect();
        match work_out(&text) {
            Ok(value) => return format_number(value),
            // Words, or a plain number: an expression may still start further on.
            Err(Stop::Unreadable) => continue,
            // A whole sum with no answer: nothing inside it is worked out instead.
            Err(Stop::NoAnswer) => return None,
        }
    }
    None
}

/// Whether an expression may start at `start`: at a digit, a point, a bracket, a minus sign or
/// a name, at the start of the line or after a character that cannot run into it, and not
/// where maths before it would carry on into it. So `Lunch 12+8` starts at `12`, while the
/// `e` at the end of `side`, the `2+3` in `(2+3`, and the tail of `1/0 + 2+3` never start one.
fn starts_expression(chars: &[char], start: usize) -> bool {
    let c = chars[start];
    if !(c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, '.' | '(' | '-' | '\u{2212}')) {
        return false;
    }
    if start > 0 && joins(chars[start - 1]) {
        return false;
    }
    let Some(before) = chars[..start].iter().rposition(|c| !c.is_whitespace()) else { return true };
    if carries_on(chars[before]) {
        return false;
    }
    // A function name before it carries on too: `sqrt (` is the start, not the `(`.
    let word_start = chars[..=before].iter().rposition(|c| !c.is_ascii_lowercase()).map_or(0, |i| i + 1);
    let word: String = chars[word_start..=before].iter().collect();
    !is_name(&word)
}

/// A character an expression cannot start straight after: part of a word or a number.
fn joins(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_')
}

/// A character after which the maths carries on: a number, an operator or a bracket.
fn carries_on(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | '(' | ')' | '+' | '-' | '*' | '/' | '^' | '%' | '\u{2212}' | '\u{d7}' | '\u{f7}')
}

/// Whether `word` is a function or a constant the calculator knows, such as `sqrt` or `pi`.
pub fn is_name(word: &str) -> bool {
    Name::parse(word).is_some()
}

/// Why an expression gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// It does not read as an expression, or is only a number with nothing to work out.
    Unreadable,
    /// It reads as one, but a step of it has no finite answer.
    NoAnswer,
}

/// Works out `expr`. `None` when it does not read as an expression, when it is only a number
/// with no operation to do (`42`, `-5`, `(7)`, `pi`), or when any step of it has no finite
/// answer.
pub fn evaluate(expr: &str) -> Option<f64> {
    work_out(expr).ok()
}

fn work_out(expr: &str) -> Result<f64, Stop> {
    let tokens = tokens(expr).ok_or(Stop::Unreadable)?;
    let mut parser = Parser { tokens: &tokens, at: 0, depth: 0, operations: 0 };
    let value = parser.sum()?;
    if parser.at != tokens.len() || parser.operations == 0 {
        return Err(Stop::Unreadable);
    }
    finite(value)
}

/// `value`, or [`Stop::NoAnswer`] when it is not finite.
fn finite(value: f64) -> Result<f64, Stop> {
    if value.is_finite() { Ok(value) } else { Err(Stop::NoAnswer) }
}

/// `value` as the calculator writes it: at most 10 significant digits, no trailing zeros,
/// no `-0`, and an exponent for very large or very small numbers. `None` for a value that is
/// not finite.
pub fn format_number(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0".to_string());
    }
    // Rust's own exponent form, rounded to the digits kept: "1.234500000e3".
    let sci = format!("{:.*e}", DIGITS - 1, value);
    let (mantissa, exponent) = sci.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return Some("0".to_string());
    }
    let sign = if negative { "-" } else { "" };
    let text = if !(-6..15).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        if rest.is_empty() { format!("{sign}{first}e{exponent}") } else { format!("{sign}{first}.{rest}e{exponent}") }
    } else if exponent < 0 {
        let zeros = "0".repeat(usize::try_from(-exponent - 1).ok()?);
        format!("{sign}0.{zeros}{digits}")
    } else {
        let whole = usize::try_from(exponent).ok()? + 1;
        if digits.len() <= whole {
            format!("{sign}{digits}{}", "0".repeat(whole - digits.len()))
        } else {
            let (a, b) = digits.split_at(whole);
            format!("{sign}{a}.{b}")
        }
    };
    Some(text)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Times,
    Divide,
    Power,
    Percent,
    Open,
    Close,
    Name(Name),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Name {
    Pi,
    E,
    Sqrt,
    Sin,
    Cos,
    Tan,
    Log,
    Ln,
    Abs,
    Round,
}

impl Name {
    fn parse(word: &str) -> Option<Name> {
        Some(match word {
            "pi" => Name::Pi,
            "e" => Name::E,
            "sqrt" => Name::Sqrt,
            "sin" => Name::Sin,
            "cos" => Name::Cos,
            "tan" => Name::Tan,
            "log" => Name::Log,
            "ln" => Name::Ln,
            "abs" => Name::Abs,
            "round" => Name::Round,
            _ => return None,
        })
    }

    fn apply(self, x: f64) -> f64 {
        match self {
            Name::Sqrt => x.sqrt(),
            Name::Sin => x.sin(),
            Name::Cos => x.cos(),
            Name::Tan => x.tan(),
            Name::Log => x.log10(),
            Name::Ln => x.ln(),
            Name::Abs => x.abs(),
            Name::Round => x.round(),
            Name::Pi => std::f64::consts::PI,
            Name::E => std::f64::consts::E,
        }
    }

    fn is_constant(self) -> bool {
        matches!(self, Name::Pi | Name::E)
    }
}

/// The expression as tokens, or `None` for a character or a word the calculator does not know.
fn tokens(expr: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = expr.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                let fraction = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                // "3." and a lone "." are not numbers.
                if i == fraction {
                    return None;
                }
            }
            let text: String = chars[start..i].iter().collect();
            out.push(Token::Number(text.parse().ok()?));
            continue;
        }
        if c.is_ascii_lowercase() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_lowercase() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push(Token::Name(Name::parse(&word)?));
            continue;
        }
        out.push(match c {
            '+' => Token::Plus,
            '-' | '\u{2212}' => Token::Minus,
            '*' | '\u{d7}' => Token::Times,
            '/' | '\u{f7}' => Token::Divide,
            '^' => Token::Power,
            '%' => Token::Percent,
            '(' => Token::Open,
            ')' => Token::Close,
            _ => return None,
        });
        i += 1;
    }
    Some(out)
}

/// A recursive descent over the tokens. `operations` counts what was worked out, so a plain
/// number can be told from a sum.
struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: usize,
    operations: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }

    fn take(&mut self, token: Token) -> bool {
        if self.peek() == Some(token) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn enter(&mut self) -> Result<(), Stop> {
        self.depth += 1;
        if self.depth <= MAX_DEPTH { Ok(()) } else { Err(Stop::Unreadable) }
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// `a + b - c`
    fn sum(&mut self) -> Result<f64, Stop> {
        self.enter()?;
        let mut value = self.product()?;
        loop {
            if self.take(Token::Plus) {
                value = finite(value + self.product()?)?;
            } else if self.take(Token::Minus) {
                value = finite(value - self.product()?)?;
            } else {
                break;
            }
            self.operations += 1;
        }
        self.leave();
        Ok(value)
    }

    /// `a * b / c`
    fn product(&mut self) -> Result<f64, Stop> {
        let mut value = self.signed()?;
        loop {
            if self.take(Token::Times) {
                value = finite(value * self.signed()?)?;
            } else if self.take(Token::Divide) {
                value = finite(value / self.signed()?)?;
            } else {
                break;
            }
            self.operations += 1;
        }
        Ok(value)
    }

    /// `-a` and `+a`. A sign alone is not an operation: `-5=` is a number.
    fn signed(&mut self) -> Result<f64, Stop> {
        self.enter()?;
        let value = if self.take(Token::Minus) {
            -self.signed()?
        } else if self.take(Token::Plus) {
            self.signed()?
        } else {
            self.power()?
        };
        self.leave();
        Ok(value)
    }

    /// `a ^ b`, grouped from the right, with a sign allowed on the exponent: `2^-1`.
    fn power(&mut self) -> Result<f64, Stop> {
        let base = self.postfix()?;
        if self.take(Token::Power) {
            let exponent = self.signed()?;
            self.operations += 1;
            return finite(base.powf(exponent));
        }
        Ok(base)
    }

    /// `a%`, as many times as it is written.
    fn postfix(&mut self) -> Result<f64, Stop> {
        let mut value = self.primary()?;
        while self.take(Token::Percent) {
            value = finite(value / 100.0)?;
            self.operations += 1;
        }
        Ok(value)
    }

    /// A number, a constant, a function of a bracketed expression, or a bracketed expression.
    fn primary(&mut self) -> Result<f64, Stop> {
        match self.peek().ok_or(Stop::Unreadable)? {
            Token::Number(n) => {
                self.at += 1;
                finite(n)
            }
            Token::Name(name) if name.is_constant() => {
                self.at += 1;
                Ok(name.apply(0.0))
            }
            Token::Name(name) => {
                self.at += 1;
                let inner = self.bracketed()?;
                self.operations += 1;
                finite(name.apply(inner))
            }
            Token::Open => self.bracketed(),
            _ => Err(Stop::Unreadable),
        }
    }

    fn bracketed(&mut self) -> Result<f64, Stop> {
        if !self.take(Token::Open) {
            return Err(Stop::Unreadable);
        }
        let value = self.sum()?;
        if self.take(Token::Close) { Ok(value) } else { Err(Stop::Unreadable) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(before: &str) -> Option<String> {
        result_before(before)
    }

    #[test]
    fn the_issue_example_adds_up() {
        assert_eq!(answer("2+3=").as_deref(), Some("5"));
    }

    #[test]
    fn words_before_the_sum_are_left_out() {
        assert_eq!(answer("Lunch 12+8=").as_deref(), Some("20"));
        assert_eq!(answer("Step 1: 3+4=").as_deref(), Some("7"));
        assert_eq!(answer("a=2+3=").as_deref(), Some("5"));
        assert_eq!(answer("Total 12 * 4 =").as_deref(), Some("48"));
    }

    #[test]
    fn a_plain_number_or_constant_is_not_worked_out() {
        for before in ["42=", "-5=", "(7)=", "pi=", "e=", "3.5=", "x=", "=", ""] {
            assert_eq!(answer(before), None, "{before:?}");
        }
    }

    #[test]
    fn words_that_are_not_maths_are_left_alone() {
        for before in [
            "hello=", "a+b=", "2+=", "2^^3+4=", "x*2+3=", "2+3", "2++=", "(2+3=", "2+3)=", "3.+1=", "10:30=", "2x3=", "x2+3=", "side+5=", "2+3==",
            "2+3=5=",
        ] {
            assert_eq!(answer(before), None, "{before:?}");
        }
    }

    #[test]
    fn no_finite_answer_inserts_nothing() {
        for before in
            ["1/0=", "0/0=", "sqrt(-1)=", "ln(0)=", "log(-5)=", "10^400=", "1/0*0=", "(1/0)^0=", "1/(1/0)=", "1/0 + 2+3=", "Lunch 1/0 + 2+3="]
        {
            assert_eq!(answer(before), None, "{before:?}");
        }
    }

    #[test]
    fn precedence_and_grouping() {
        assert_eq!(answer("2+3*4=").as_deref(), Some("14"));
        assert_eq!(answer("(2+3)*4=").as_deref(), Some("20"));
        assert_eq!(answer("10-4-3=").as_deref(), Some("3"));
        assert_eq!(answer("100/10/5=").as_deref(), Some("2"));
        assert_eq!(answer("2^3^2=").as_deref(), Some("512"));
        assert_eq!(answer("-2^2=").as_deref(), Some("-4"));
        assert_eq!(answer("2^-1=").as_deref(), Some("0.5"));
        assert_eq!(answer("-(2+3)*2=").as_deref(), Some("-10"));
        assert_eq!(answer("2*3*4=").as_deref(), Some("24"));
        assert_eq!(answer("2*-3*4=").as_deref(), Some("-24"));
        assert_eq!(answer("pi*2*0=").as_deref(), Some("0"));
    }

    #[test]
    fn other_ways_to_write_the_operators() {
        assert_eq!(answer("6\u{d7}7=").as_deref(), Some("42"));
        assert_eq!(answer("9\u{f7}3=").as_deref(), Some("3"));
        assert_eq!(answer("9\u{2212}3=").as_deref(), Some("6"));
    }

    #[test]
    fn percent_is_postfix_and_divides_by_100() {
        assert_eq!(answer("50%=").as_deref(), Some("0.5"));
        assert_eq!(answer("100+10%=").as_deref(), Some("100.1"));
        assert_eq!(answer("200*15%=").as_deref(), Some("30"));
        assert_eq!(answer("(50+50)%=").as_deref(), Some("1"));
        assert_eq!(answer("%5="), None);
    }

    #[test]
    fn functions_and_constants() {
        assert_eq!(answer("sqrt(16)=").as_deref(), Some("4"));
        assert_eq!(answer("sqrt(2)=").as_deref(), Some("1.414213562"));
        assert_eq!(answer("log(1000)=").as_deref(), Some("3"));
        assert_eq!(answer("ln(e)=").as_deref(), Some("1"));
        assert_eq!(answer("abs(-7)=").as_deref(), Some("7"));
        assert_eq!(answer("round(2.5)=").as_deref(), Some("3"));
        assert_eq!(answer("round(-2.5)=").as_deref(), Some("-3"));
        assert_eq!(answer("cos(0)=").as_deref(), Some("1"));
        assert_eq!(answer("sin(pi/2)=").as_deref(), Some("1"));
        assert_eq!(answer("tan(pi/4)=").as_deref(), Some("1"));
        assert_eq!(answer("2*pi=").as_deref(), Some("6.283185307"));
        assert_eq!(answer("e*1=").as_deref(), Some("2.718281828"));
        // A function needs its parentheses, and a name it does not know is not maths.
        assert_eq!(answer("sqrt 16="), None);
        assert_eq!(answer("cube(2)="), None);
        assert_eq!(answer("SQRT(16)="), None);
    }

    #[test]
    fn trigonometry_is_in_radians() {
        // In degrees this would be 0.5.
        assert_eq!(answer("sin(30)=").as_deref(), Some("-0.9880316241"));
    }

    #[test]
    fn answers_keep_ten_significant_digits_without_trailing_zeros() {
        assert_eq!(answer("0.1+0.2=").as_deref(), Some("0.3"));
        assert_eq!(answer("2/3=").as_deref(), Some("0.6666666667"));
        assert_eq!(answer("1/3*3=").as_deref(), Some("1"));
        assert_eq!(answer("1.50+1.50=").as_deref(), Some("3"));
        assert_eq!(answer("123456789*10=").as_deref(), Some("1234567890"));
        assert_eq!(answer("1234567891*10=").as_deref(), Some("12345678910"));
        assert_eq!(answer("12345678912*10=").as_deref(), Some("123456789100"));
    }

    #[test]
    fn very_large_and_very_small_answers_use_an_exponent() {
        assert_eq!(answer("2^100=").as_deref(), Some("1.2676506e30"));
        assert_eq!(answer("10^15=").as_deref(), Some("1e15"));
        assert_eq!(answer("10^14=").as_deref(), Some("100000000000000"));
        assert_eq!(answer("1/10^6=").as_deref(), Some("0.000001"));
        assert_eq!(answer("1/10^7=").as_deref(), Some("1e-7"));
        assert_eq!(answer("-3/10^9=").as_deref(), Some("-3e-9"));
    }

    #[test]
    fn never_minus_zero() {
        assert_eq!(answer("-0*1=").as_deref(), Some("0"));
        assert_eq!(answer("0*-5=").as_deref(), Some("0"));
        assert_eq!(format_number(-0.0).as_deref(), Some("0"));
    }

    #[test]
    fn negative_answers_and_decimals() {
        assert_eq!(answer("3-5=").as_deref(), Some("-2"));
        assert_eq!(answer(".5+.25=").as_deref(), Some("0.75"));
        assert_eq!(answer("-1.25*2=").as_deref(), Some("-2.5"));
    }

    #[test]
    fn format_number_refuses_what_is_not_finite() {
        assert_eq!(format_number(f64::NAN), None);
        assert_eq!(format_number(f64::INFINITY), None);
        assert_eq!(format_number(f64::NEG_INFINITY), None);
    }

    #[test]
    fn deep_nesting_is_refused_rather_than_overflowing() {
        let deep = format!("{}1+1{}=", "(".repeat(500), ")".repeat(500));
        assert_eq!(answer(&deep), None);
        assert_eq!(evaluate(&format!("{}1+1", "-".repeat(500))), None);
        let fine = format!("{}1+1{}=", "(".repeat(20), ")".repeat(20));
        assert_eq!(answer(&fine).as_deref(), Some("2"));
    }

    #[test]
    fn the_end_of_a_longer_sum_is_never_worked_out_on_its_own() {
        // 201 characters: too long to read, and its tail is not a sum of its own.
        let long = format!("{}1=", "1 + ".repeat(50));
        assert_eq!(answer(&long), None);
        let long = format!("sqrt ({}1)=", "1 + ".repeat(49));
        assert_eq!(answer(&long), None);
        assert_eq!(answer("sqrt (8+8)=").as_deref(), Some("4"));
        for before in ["x + 2+3=", "1 2+3=", "2^^3+4=", "* 2+3="] {
            assert_eq!(answer(before), None, "{before:?}");
        }
    }

    #[test]
    fn names_are_known() {
        assert!(is_name("pi") && is_name("sqrt") && is_name("e"));
        assert!(!is_name("every") && !is_name("word") && !is_name(""));
    }

    #[test]
    fn only_the_end_of_a_long_line_is_read() {
        let line = format!("{} 2+3=", "word ".repeat(1000));
        assert_eq!(answer(&line).as_deref(), Some("5"));
    }
}
