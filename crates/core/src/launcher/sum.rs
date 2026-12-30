//! The calculator.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sum {
	/// Nothing to show yet.
	Unfinished,
	Result(String),
	Problem(&'static str),
}

/// A result with a space between thousands, for reading.
pub fn grouped(number: &str) -> String {
	let digits = number.trim_start_matches('-');
	let whole = digits.find(['.', 'e']).unwrap_or(digits.len());
	let start = number.len() - digits.len();
	let mut text = number[..start].to_string();
	for (at, c) in digits.char_indices() {
		if at > 0 && at < whole && (whole - at).is_multiple_of(3) {
			text.push(' ');
		}
		text.push(c);
	}
	text
}

const ZERO: Sum = Sum::Problem("Can’t divide by zero");
const UNREAL: Sum = Sum::Problem("No real result");
const MAX_DEPTH: u32 = 100;

pub fn solve(text: &str) -> Sum {
	let Some(tokens) = tokens(text) else {
		return Sum::Unfinished;
	};
	let mut parser = Parser {
		tokens: &tokens,
		depth: 0,
	};
	match parser.sum() {
		Ok(_) if !parser.tokens.is_empty() => Sum::Unfinished,
		Ok(value) => Sum::Result(show(value)),
		Err(e) => e,
	}
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
	Number(f64),
	Name(String),
	Sign(char),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
	let chars: Vec<char> = text.to_lowercase().chars().collect();
	let mut tokens = Vec::new();
	let mut at = 0;
	let while_from = |from: usize, fits: fn(char) -> bool| {
		from + chars[from..].iter().take_while(|c| fits(**c)).count()
	};
	let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
	while at < chars.len() {
		let start = at;
		match chars[at] {
			c if c.is_whitespace() => at += 1,
			'0'..='9' | '.' | ',' => {
				at = while_from(at, |c| c.is_ascii_digit() || ".,".contains(c));
				// 1e3 and 1e-3, but not the start of a name.
				if chars.get(at) == Some(&'e') {
					let sign = matches!(chars.get(at + 1), Some('+' | '-'));
					let power = at + 1 + sign as usize;
					if digit(power) {
						at = while_from(power, |c| c.is_ascii_digit());
					}
				}
				let number: String = chars[start..at].iter().collect();
				tokens.push(Token::Number(number.replace(',', ".").parse().ok()?));
			}
			c if c.is_alphabetic() => {
				at = while_from(at, char::is_alphabetic);
				tokens.push(Token::Name(chars[start..at].iter().collect()));
			}
			c => {
				tokens.push(Token::Sign(match c {
					'×' | '·' => '*',
					'÷' | ':' => '/',
					'−' | '–' => '-',
					'+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' => c,
					_ => return None,
				}));
				at += 1;
			}
		}
	}
	Some(tokens)
}

struct Parser<'a> {
	tokens: &'a [Token],
	depth: u32,
}

type Value = Result<f64, Sum>;

impl Parser<'_> {
	fn take(&mut self, sign: char) -> bool {
		let found = self.tokens.first() == Some(&Token::Sign(sign));
		if found {
			self.tokens = &self.tokens[1..];
		}
		found
	}

	fn sum(&mut self) -> Value {
		let mut value = self.product()?;
		loop {
			let minus = match self.tokens.first() {
				Some(Token::Sign('+')) => false,
				Some(Token::Sign('-')) => true,
				_ => return Ok(value),
			};
			self.tokens = &self.tokens[1..];
			let start = self.tokens;
			let mut other = self.product()?;
			// 50+10% is 10% more than 50.
			if let [Token::Number(_), Token::Sign('%')] = start[..start.len() - self.tokens.len()] {
				other *= value;
			}
			if minus {
				other = -other;
			}
			let result = value + other;
			// 0.3-0.1-0.2 leaves a tiny rest otherwise.
			let noise = value.abs().max(other.abs()) * 1e-15;
			value = checked(if result.abs() <= noise { 0.0 } else { result })?;
		}
	}

	fn product(&mut self) -> Value {
		let mut value = self.signed()?;
		loop {
			value = if self.take('*') {
				value * self.signed()?
			} else if self.take('/') {
				let by = self.signed()?;
				if by == 0.0 {
					return Err(ZERO);
				}
				value / by
			} else if matches!(self.tokens.first(), Some(Token::Name(_) | Token::Sign('('))) {
				value * self.power()?
			} else {
				return Ok(value);
			};
			value = checked(value)?;
		}
	}

	fn signed(&mut self) -> Value {
		self.depth += 1;
		if self.depth > MAX_DEPTH {
			return Err(Sum::Unfinished);
		}
		let value = if self.take('-') {
			-self.signed()?
		} else {
			self.power()?
		};
		self.depth -= 1;
		Ok(value)
	}

	fn power(&mut self) -> Value {
		let base = self.single()?;
		if !self.take('^') {
			return Ok(base);
		}
		let power = self.signed()?;
		if base == 0.0 && power < 0.0 {
			return Err(ZERO);
		}
		checked(base.powf(power))
	}

	fn single(&mut self) -> Value {
		let Some((token, rest)) = self.tokens.split_first() else {
			return Err(Sum::Unfinished);
		};
		self.tokens = rest;
		let mut value = match token {
			Token::Number(value) => *value,
			Token::Sign('(') => {
				let value = self.sum()?;
				if !self.take(')') {
					return Err(Sum::Unfinished);
				}
				value
			}
			Token::Name(name) if name == "pi" || name == "π" => std::f64::consts::PI,
			Token::Name(name) => {
				let function: fn(f64) -> f64 = match name.as_str() {
					"sqrt" => f64::sqrt,
					"sin" => |x| tidy(x.sin()),
					"cos" => |x| tidy(x.cos()),
					"tan" => |x| tidy(x.tan()),
					"ln" => f64::ln,
					"log" => f64::log10,
					_ => return Err(Sum::Unfinished),
				};
				let of = self.signed()?;
				if of <= 0.0 && ["ln", "log"].contains(&name.as_str()) {
					return Err(UNREAL);
				}
				checked(function(of))?
			}
			Token::Sign(_) => return Err(Sum::Unfinished),
		};
		while self.take('%') {
			value /= 100.0;
		}
		Ok(value)
	}
}

/// Pi isn't exact, so `sin(pi)` isn't either.
fn tidy(value: f64) -> f64 {
	if value.abs() < 1e-15 { 0.0 } else { value }
}

fn checked(value: f64) -> Value {
	if value.is_nan() {
		Err(UNREAL)
	} else if value.is_infinite() {
		Err(Sum::Problem("Too big"))
	} else {
		Ok(value)
	}
}

/// 12 digits, which hides that computers can't store 0.1 exactly.
fn show(value: f64) -> String {
	let value: f64 = format!("{value:.11e}").parse().unwrap_or(value);
	if value == 0.0 {
		"0".into()
	} else if (1e-6..1e15).contains(&value.abs()) {
		value.to_string()
	} else {
		format!("{value:e}")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn results() {
		for (sum, want) in [
			("(1920-600)/2", "660"),
			("0.1+0.2", "0.3"),
			("0,5*2", "1"),
			("2+3*4", "14"),
			(" 2 + 3 ", "5"),
			("-2^2", "-4"),
			("2^-1", "0.5"),
			("2^3^2", "512"),
			("10-2-3", "5"),
			("--2", "2"),
			("200*15%", "30"),
			("50%", "0.5"),
			("50+10%", "55"),
			("200-25%", "150"),
			("100+10%+10%", "121"),
			("(50+50)-10%", "90"),
			("50+2*10%", "50.2"),
			("50+10%*2", "50.2"),
			("2(3+4)", "14"),
			("2pi", "6.28318530718"),
			("(1+1)(2+2)", "8"),
			("sqrt(2)", "1.41421356237"),
			("SQRT 16", "4"),
			("sin(pi)", "0"),
			("cos(0)", "1"),
			("tan(0)", "0"),
			("log(1000)", "3"),
			("ln(1)", "0"),
			("1e3", "1000"),
			("1.5e-3", "0.0015"),
			("3×4÷2−1", "5"),
			("1/3", "0.333333333333"),
			("2^70", "1.18059162072e21"),
			("1/2^70", "8.47032947254e-22"),
			("0-0", "0"),
			("123456789*10", "1234567890"),
		] {
			assert_eq!(solve(sum), Sum::Result(want.into()), "{sum}");
		}
	}

	#[test]
	fn long_numbers_get_spaces() {
		for (number, want) in [
			("660", "660"),
			("15588", "15 588"),
			("-1234567.12345", "-1 234 567.12345"),
			("1.18059162072e21", "1.18059162072e21"),
		] {
			assert_eq!(grouped(number), want);
		}
	}

	#[test]
	fn unfinished() {
		for sum in [
			"", " ", "2+", "(2", "sq", "sqrt", "2..3", "1,2,3", ")", "2)", "abc", "2 3", "*", "()",
			"%",
		] {
			assert_eq!(solve(sum), Sum::Unfinished, "{sum}");
		}
	}

	#[test]
	fn problems() {
		for (sum, want) in [
			("1/0", "Can’t divide by zero"),
			("0/0", "Can’t divide by zero"),
			("1/(2-2)", "Can’t divide by zero"),
			("sqrt(-1)", "No real result"),
			("ln(0)", "No real result"),
			("log(-5)", "No real result"),
			("(-8)^0.5", "No real result"),
			("0^-1", "Can’t divide by zero"),
			("9^9^9", "Too big"),
		] {
			assert_eq!(solve(sum), Sum::Problem(want), "{sum}");
		}
	}

	#[test]
	fn endless_brackets_are_no_crash() {
		for part in ["(", "-", "sqrt ", "2^"] {
			assert_eq!(solve(&part.repeat(10_000)), Sum::Unfinished);
		}
	}
}
