//! Calculatrice du lanceur : `+ - * / ^`, parenthèses, pourcentages, quelques
//! fonctions et constantes. La virgule vaut le point décimal.

use std::f64::consts::{E, PI};

/// Résultat à afficher, ou `None` si la saisie n'est pas un calcul.
pub fn evaluate(input: &str) -> Option<String> {
    let chars: Vec<char> = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            ',' => '.',
            '×' => '*',
            '÷' => '/',
            '−' => '-',
            other => other.to_ascii_lowercase(),
        })
        .collect();
    let mut parser = Parser {
        chars,
        position: 0,
        depth: 0,
        calculated: false,
    };
    let value = parser.sum()?;
    // Un nombre seul n'est pas un calcul.
    let complete = parser.position == parser.chars.len() && parser.calculated;
    (complete && value.is_finite()).then(|| format(value))
}

fn format(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() >= 1e15 || value.abs() < 1e-9 {
        return format!("{value:e}");
    }
    let text = format!("{value:.10}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

struct Parser {
    chars: Vec<char>,
    position: usize,
    depth: u32,
    calculated: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn eat(&mut self, expected: char) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.position += 1;
        }
        found
    }

    fn sum(&mut self) -> Option<f64> {
        // Évite un débordement de pile sur « ((((((… ».
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut value = self.product()?;
        loop {
            if self.eat('+') {
                value += self.product()?;
            } else if self.eat('-') {
                value -= self.product()?;
            } else {
                break;
            }
            self.calculated = true;
        }
        self.depth -= 1;
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        loop {
            if self.eat('*') || self.eat('x') {
                value *= self.unary()?;
            } else if self.eat('/') {
                value /= self.unary()?;
            } else {
                return Some(value);
            }
            self.calculated = true;
        }
    }

    fn unary(&mut self) -> Option<f64> {
        let mut negative = false;
        loop {
            if self.eat('-') {
                negative = !negative;
            } else if !self.eat('+') {
                break;
            }
        }
        let value = self.power()?;
        Some(if negative { -value } else { value })
    }

    fn power(&mut self) -> Option<f64> {
        let mut value = self.primary()?;
        while self.eat('%') {
            value /= 100.0;
            self.calculated = true;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 64 {
                return None;
            }
            value = value.powf(self.unary()?);
            self.depth -= 1;
            self.calculated = true;
        }
        Some(value)
    }

    fn primary(&mut self) -> Option<f64> {
        if self.eat('(') {
            let value = self.sum()?;
            // La parenthèse finale peut manquer pendant la saisie.
            if !self.eat(')') && self.position < self.chars.len() {
                return None;
            }
            return Some(value);
        }
        let start = self.position;
        if self.peek()?.is_ascii_digit() || self.peek() == Some('.') {
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.position += 1;
            }
            let text: String = self.chars[start..self.position].iter().collect();
            return text.parse().ok();
        }
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == 'π')
        {
            self.position += 1;
        }
        let word: String = self.chars[start..self.position].iter().collect();
        let function: fn(f64) -> f64 = match word.as_str() {
            "pi" | "π" => return Some(PI),
            "e" => return Some(E),
            "sqrt" | "racine" => f64::sqrt,
            "sin" => f64::sin,
            "cos" => f64::cos,
            "tan" => f64::tan,
            "ln" => f64::ln,
            "log" => f64::log10,
            "abs" => f64::abs,
            "round" => f64::round,
            _ => return None,
        };
        if self.peek() != Some('(') {
            return None;
        }
        let argument = self.primary()?;
        self.calculated = true;
        Some(function(argument))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations() {
        for (input, expected) in [
            ("1+2*3", "7"),
            ("(1 + 2) × 3", "9"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("10/4", "2.5"),
            ("3,5+1", "4.5"),
            ("200*15%", "30"),
            ("sqrt(16)", "4"),
            ("0.1+0.2", "0.3"),
            ("2x4", "8"),
        ] {
            assert_eq!(evaluate(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn not_calculations() {
        for input in ["42", "chrome", "1+", "1/0", "", "e", "x", "(((("] {
            assert_eq!(evaluate(input), None, "{input}");
        }
        assert_eq!(evaluate(&"(".repeat(10_000)), None);
    }
}
