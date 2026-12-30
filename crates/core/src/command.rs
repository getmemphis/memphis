/// One command line, split back into `args` by the program that gets it.
pub fn join_args(args: &[String]) -> String {
	let quoted: Vec<_> = args.iter().map(|arg| quote(arg)).collect();
	quoted.join(" ")
}

fn quote(arg: &str) -> String {
	if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
		return arg.into();
	}
	let mut quoted = String::from('"');
	let mut backslashes = 0;
	for c in arg.chars() {
		// Backslashes only need doubling in front of a quote.
		if c == '"' {
			quoted.push_str(&"\\".repeat(backslashes + 1));
		}
		backslashes = if c == '\\' { backslashes + 1 } else { 0 };
		quoted.push(c);
	}
	quoted.push_str(&"\\".repeat(backslashes));
	quoted.push('"');
	quoted
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn quotes_only_when_needed() {
		for (args, line) in [
			(&["/k", "dir"][..], "/k dir"),
			(&[], ""),
			(&["a b"], r#""a b""#),
			(&[""], r#""""#),
			(&[r#"say "hi""#], r#""say \"hi\"""#),
			(&[r"C:\my dir\"], r#""C:\my dir\\""#),
			(&[r"C:\dir\"], r"C:\dir\"),
			(&[r#"\""#], r#""\\\"""#),
		] {
			let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
			assert_eq!(join_args(&args), line);
		}
	}
}
