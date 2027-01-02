//! What a request to the model costs, worked out from token counts and a
//! table of prices, so that the month's spending can be held under the
//! owner's ceiling. Nothing here talks to the model.

use std::fmt;

/// What a request to the model was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Task {
    /// The few words sent to check that the key works.
    Test,
    /// Reading the photos of one book.
    Extract,
    /// Trying a model on the owner's sample photos.
    Compare,
    /// Writing a description and categories for one work.
    Describe,
}

impl Task {
    pub const ALL: [Self; 4] = [Self::Test, Self::Extract, Self::Compare, Self::Describe];

    /// The word stored for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Extract => "extract",
            Self::Compare => "compare",
            Self::Describe => "describe",
        }
    }

    pub fn from_stored(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|task| task.as_str() == word)
    }
}

/// The tokens one request used, as the model's reply counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

/// An amount of money in millionths of a US dollar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Micros(pub u64);

impl Micros {
    pub const fn from_cents(cents: u64) -> Self {
        Self(cents.saturating_mul(10_000))
    }

    pub const fn plus(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// As dollars and cents, rounded up to the next cent so that an amount
/// spent never reads as nothing.
impl fmt::Display for Micros {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cents = self.0.div_ceil(10_000);
        write!(f, "${}.{:02}", cents / 100, cents % 100)
    }
}

/// A model's price in US cents for a million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Price {
    pub input: u64,
    pub output: u64,
}

/// Published prices, by the start of the model's name. Checked against
/// Anthropic's price list in December 2026; a model costs what the
/// longest matching name here says.
///
/// Where a model has two prices by the length of the prompt, the higher
/// is used.
pub const PRICES: &[(&str, Price)] = &[
    ("claude-opus-5-6", Price::new(400, 2000)),
    ("claude-opus-5-5", Price::new(400, 2000)),
    ("claude-opus-5", Price::new(500, 2500)),
    ("claude-opus-4", Price::new(500, 2500)),
    ("claude-sonnet-5", Price::new(200, 1000)),
    ("claude-sonnet-4", Price::new(300, 1500)),
    ("claude-haiku-5-5", Price::new(50, 250)),
    ("claude-haiku-4-5", Price::new(100, 500)),
];

/// What a model not in [`PRICES`] is taken to cost: as much as the
/// dearest model Anthropic sells, so a name the app does not know is
/// never counted as cheap.
pub const UNKNOWN_MODEL: Price = Price::new(1000, 5000);

impl Price {
    pub const fn new(input: u64, output: u64) -> Self {
        Self { input, output }
    }

    /// The price of `model`, by the longest name in [`PRICES`] that it
    /// starts with.
    pub fn of(model: &str) -> Self {
        PRICES
            .iter()
            .filter(|(name, _)| model.starts_with(name))
            .max_by_key(|(name, _)| name.len())
            .map_or(UNKNOWN_MODEL, |(_, price)| *price)
    }

    /// What `usage` costs, rounded up. Tokens read from or written to
    /// the prompt cache are counted at twice the input price, which is
    /// the most either is ever charged; the app does not use the cache.
    pub fn cost(self, usage: Usage) -> Micros {
        let cached = usage
            .cache_read_tokens
            .saturating_add(usage.cache_write_tokens);
        // Cents for a million tokens, times tokens, is hundredths of a
        // millionth of a dollar.
        let hundredths = usage
            .input_tokens
            .saturating_mul(self.input)
            .saturating_add(cached.saturating_mul(self.input).saturating_mul(2))
            .saturating_add(usage.output_tokens.saturating_mul(self.output));
        Micros(hundredths.div_ceil(100))
    }
}

/// The models the owner can pick from, dearest first, with what each
/// is called on screen.
pub const MODELS: [(&str, &str); 3] = [
    ("claude-opus-5-6", "Claude Opus 5.6"),
    ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
];
/// The model used unless the owner picks another.
pub const DEFAULT_MODEL: &str = MODELS[0].0;

/// The monthly ceiling a new reading list starts with: 30 US dollars.
pub const DEFAULT_CEILING_CENTS: u32 = 3000;
/// The highest ceiling that can be set: 1,000 US dollars.
pub const MAX_CEILING_CENTS: u32 = 100_000;

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
            ..Usage::default()
        }
    }

    #[test]
    fn a_million_tokens_cost_the_listed_price() {
        let opus = Price::of("claude-opus-5-6");
        assert_eq!(opus.cost(usage(1_000_000, 0)), Micros(4_000_000));
        assert_eq!(opus.cost(usage(0, 1_000_000)), Micros(20_000_000));
        let haiku = Price::of("claude-haiku-5-5");
        assert_eq!(haiku.cost(usage(1_000_000, 1_000_000)), Micros(3_000_000));
    }

    #[test]
    fn a_typical_book_costs_a_few_cents() {
        // Three photos and a prompt in, a drafted entry and some
        // thinking out.
        let cost = Price::of("claude-opus-5-6").cost(usage(6_000, 1_500));
        assert_eq!(cost, Micros(54_000));
        assert_eq!(cost.to_string(), "$0.06");
    }

    #[test]
    fn the_longest_matching_name_sets_the_price() {
        assert_eq!(Price::of("claude-opus-5-6"), Price::new(400, 2000));
        assert_eq!(Price::of("claude-opus-5"), Price::new(500, 2500));
        assert_eq!(Price::of("claude-opus-4-8"), Price::new(500, 2500));
        assert_eq!(Price::of("claude-sonnet-5-6"), Price::new(200, 1000));
        // A dated name, as some replies give it.
        assert_eq!(Price::of("claude-haiku-5-5-20261001"), Price::new(50, 250));
    }

    #[test]
    fn an_unknown_model_is_never_counted_as_cheap() {
        for name in ["", "claude-fable-5-2", "gpt-9", "claude", "CLAUDE-OPUS-5-6"] {
            assert_eq!(Price::of(name), UNKNOWN_MODEL, "{name}");
        }
        for (_, price) in PRICES {
            assert!(price.input <= UNKNOWN_MODEL.input);
            assert!(price.output <= UNKNOWN_MODEL.output);
        }
    }

    #[test]
    fn cost_rounds_up_and_never_overflows() {
        let haiku = Price::of("claude-haiku-5-5");
        assert_eq!(haiku.cost(usage(1, 0)), Micros(1));
        assert_eq!(haiku.cost(Usage::default()), Micros(0));
        let huge = Usage {
            input_tokens: u64::MAX,
            output_tokens: u64::MAX,
            cache_read_tokens: u64::MAX,
            cache_write_tokens: u64::MAX,
        };
        assert_eq!(UNKNOWN_MODEL.cost(huge), Micros(u64::MAX.div_ceil(100)));
        assert_eq!(Micros(u64::MAX).plus(Micros(1)), Micros(u64::MAX));
    }

    #[test]
    fn cached_tokens_are_counted_at_their_dearest() {
        let opus = Price::of("claude-opus-5-6");
        let cached = Usage {
            cache_read_tokens: 500_000,
            cache_write_tokens: 500_000,
            ..Usage::default()
        };
        assert_eq!(opus.cost(cached), Micros(8_000_000));
    }

    #[test]
    fn money_reads_as_dollars_and_cents() {
        assert_eq!(Micros(0).to_string(), "$0.00");
        assert_eq!(Micros(1).to_string(), "$0.01");
        assert_eq!(Micros(10_000).to_string(), "$0.01");
        assert_eq!(Micros(10_001).to_string(), "$0.02");
        assert_eq!(Micros::from_cents(3000).to_string(), "$30.00");
        assert_eq!(Micros::from_cents(123_456).to_string(), "$1234.56");
    }

    #[test]
    fn every_model_offered_has_a_listed_price() {
        for (model, _) in MODELS {
            assert_ne!(Price::of(model), UNKNOWN_MODEL, "{model}");
        }
        assert_eq!(DEFAULT_MODEL, "claude-opus-5-6");
    }

    #[test]
    fn tasks_are_stored_as_words() {
        for task in Task::ALL {
            assert_eq!(Task::from_stored(task.as_str()), Some(task));
        }
        assert_eq!(Task::from_stored("Extract"), None);
    }
}
