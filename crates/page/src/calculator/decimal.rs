//! The numbers of the calculator, decimal and exact: a whole number over a power of ten. And the store of work from
//! which every step with them is paid, so that no text takes long or much memory.

use super::NoResult;
use num_bigint::{BigInt, BigUint, Sign};

/// The digits a number may have, before and behind the point together.
const DIGITS: u32 = 10_000;
/// The bits of `10^DIGITS`, the first number that is too long.
const BITS: u64 = 33_220;
/// The places behind the point of what need not come out even.
const PLACES: u32 = 20;

/// The work that is left for the whole text. A unit is about what two words of a number cost each other.
pub(super) struct Store {
    left: u64,
    /// Something could not be paid: this line and all below are too much.
    pub(super) is_empty: bool,
}

impl Store {
    pub(super) fn new(left: u64) -> Self {
        Store { left, is_empty: false }
    }

    pub(super) fn pay(&mut self, cost: u64) -> Result<(), NoResult> {
        let left = self.left.checked_sub(cost);
        self.left = left.unwrap_or(0);
        self.is_empty |= left.is_none();
        left.map(drop).ok_or(NoResult::TooLarge)
    }
}

/// How many words of 64 bits a number of so many bits takes.
pub(super) fn words(bits: u64) -> u64 {
    bits / 64 + 1
}

/// Ten to the `n`. Nobody asks for more than a few times `DIGITS`.
pub(super) fn ten(n: u32, store: &mut Store) -> Result<BigUint, NoResult> {
    let size = words(u64::from(n) * 10 / 3);
    store.pay(size * size)?;
    Ok(BigUint::from(10u32).pow(n))
}

/// `num / den`, half away from zero. `den` isn't zero.
pub(super) fn rounded(num: BigUint, den: &BigUint, store: &mut Store) -> Result<BigUint, NoResult> {
    let quotient = words(num.bits().saturating_sub(den.bits()));
    store.pay(quotient * words(den.bits()) + words(num.bits()))?;
    Ok(((num << 1u32) + den) / (den << 1u32))
}

/// `whole / 10^places`. No zero stands at the end behind the point.
pub(super) struct Decimal {
    pub(super) whole: BigInt,
    pub(super) places: u32,
}

impl Decimal {
    fn new(whole: BigInt, places: u32, store: &mut Store) -> Result<Self, NoResult> {
        // what a number costs to keep, whatever made it
        store.pay(64 + 16 * words(whole.bits()))?;
        let mut number = Decimal { whole, places };
        number.drop_zeros(store)?;
        let bits = number.whole.bits();
        if number.places > DIGITS || bits > BITS || bits == BITS && *number.whole.magnitude() >= ten(DIGITS, store)? {
            return Err(NoResult::TooLarge);
        }
        Ok(number)
    }

    fn drop_zeros(&mut self, store: &mut Store) -> Result<(), NoResult> {
        // zero has no binary zeros to count and keeps no places
        let Some(twos) = self.whole.magnitude().trailing_zeros() else {
            self.places = 0;
            return Ok(());
        };
        // a number that ends in k zeros ends in as many binary ones, which bounds what to try
        let mut k = u32::try_from(twos).unwrap_or(u32::MAX).min(self.places);
        while k > 0 {
            let divisor = BigInt::from(ten(k, store)?);
            store.pay(words(self.whole.bits()) * words(divisor.bits()))?;
            if (&self.whole % &divisor).sign() == Sign::NoSign {
                self.whole /= &divisor;
                self.places -= k;
                k = k.min(self.places);
            } else {
                k /= 2;
            }
        }
        Ok(())
    }

    /// `whole / 10^places` where `places` may be anything.
    fn scaled(mut whole: BigInt, places: i64, store: &mut Store) -> Result<Self, NoResult> {
        if whole.sign() == Sign::NoSign {
            return Decimal::new(whole, 0, store);
        }
        if places < -i64::from(DIGITS) || places > 2 * i64::from(DIGITS) {
            return Err(NoResult::TooLarge);
        }
        if places < 0 {
            let factor = BigInt::from(ten(places.unsigned_abs() as u32, store)?);
            store.pay(words(whole.bits()) * words(factor.bits()))?;
            whole *= factor;
        }
        Decimal::new(whole, places.max(0) as u32, store)
    }

    pub(super) fn from_u32(n: u32, store: &mut Store) -> Result<Self, NoResult> {
        Decimal::new(BigInt::from(n), 0, store)
    }

    /// A number as written: digits of `radix` before and behind the point, commas among the former, then `e` or `%`.
    pub(super) fn from_digits(
        radix: u32,
        whole: &str,
        part: &str,
        exponent: i64,
        percent: bool,
        store: &mut Store,
    ) -> Result<Self, NoResult> {
        let digits: Vec<u8> = whole.bytes().chain(part.bytes()).filter(|b| *b != b',').collect();
        let part = part.len() as u64;
        let size = words(digits.len() as u64 * 4);
        store.pay(size * size + digits.len() as u64)?;
        // no digit at all is not handed in; if it were, it would be no number
        let mut number = BigUint::parse_bytes(&digits, radix).ok_or(NoResult::NoNumber)?;
        let places = if radix == 10 {
            (part as i64).saturating_sub(exponent)
        } else {
            // 1/2^k is 5^k/10^k
            let k = part * u64::from(radix.trailing_zeros());
            if k > u64::from(DIGITS) {
                return Err(NoResult::TooLarge);
            }
            let five = words(k * 3);
            store.pay(five * five + words(number.bits()) * five)?;
            number *= BigUint::from(5u32).pow(k as u32);
            k as i64
        };
        Decimal::scaled(number.into(), places.saturating_add(if percent { 2 } else { 0 }), store)
    }

    /// The number that the shortest digits of `x` name.
    fn from_float(x: f64, store: &mut Store) -> Result<Self, NoResult> {
        if !x.is_finite() {
            return Err(NoResult::NoNumber);
        }
        let text = format!("{x:e}");
        let (mantissa, exponent) = text.split_once('e').ok_or(NoResult::NoNumber)?;
        let behind = mantissa.split_once('.').map_or(0, |(_, part)| part.len() as i64);
        let whole: BigInt = mantissa.replace('.', "").parse().map_err(|_| NoResult::NoNumber)?;
        let exponent: i64 = exponent.parse().map_err(|_| NoResult::NoNumber)?;
        Decimal::scaled(whole, behind - exponent, store)
    }

    fn float(&self, store: &mut Store) -> Result<f64, NoResult> {
        let size = words(self.whole.bits());
        store.pay(size * size + 500)?;
        format!("{}e-{}", self.whole, self.places).parse().map_err(|_| NoResult::NoNumber)
    }

    /// Worked out as `f64` works it out.
    pub(super) fn through(&self, f: fn(f64) -> f64, store: &mut Store) -> Result<Self, NoResult> {
        let x = self.float(store)?;
        Decimal::from_float(f(x), store)
    }

    fn is_negative(&self) -> bool {
        self.whole.sign() == Sign::Minus
    }

    /// The whole number of this one, over `10^places`; `places` is not less than its own.
    fn at(&self, places: u32, store: &mut Store) -> Result<BigInt, NoResult> {
        if places == self.places {
            store.pay(words(self.whole.bits()))?;
            return Ok(self.whole.clone());
        }
        let factor = BigInt::from(ten(places - self.places, store)?);
        store.pay(words(self.whole.bits()) * words(factor.bits()))?;
        Ok(&self.whole * factor)
    }

    pub(super) fn plus(&self, other: &Self, store: &mut Store) -> Result<Self, NoResult> {
        let places = self.places.max(other.places);
        Decimal::new(self.at(places, store)? + other.at(places, store)?, places, store)
    }

    pub(super) fn minus(&self, other: &Self, store: &mut Store) -> Result<Self, NoResult> {
        let places = self.places.max(other.places);
        Decimal::new(self.at(places, store)? - other.at(places, store)?, places, store)
    }

    pub(super) fn times(&self, other: &Self, store: &mut Store) -> Result<Self, NoResult> {
        store.pay(words(self.whole.bits()) * words(other.whole.bits()))?;
        Decimal::new(&self.whole * &other.whole, self.places + other.places, store)
    }

    pub(super) fn divided(&self, by: &Self, store: &mut Store) -> Result<Self, NoResult> {
        if by.whole.sign() == Sign::NoSign {
            return Err(NoResult::NoNumber);
        }
        // the quotient times 10^PLACES is a / b times 10^shift
        let shift = i64::from(PLACES) + i64::from(by.places) - i64::from(self.places);
        let factor = ten(shift.unsigned_abs() as u32, store)?;
        let (mut num, mut den) = (self.whole.magnitude().clone(), by.whole.magnitude().clone());
        let longer = if shift < 0 { &mut den } else { &mut num };
        store.pay(words(longer.bits()) * words(factor.bits()))?;
        *longer *= factor;
        let sign = if self.is_negative() == by.is_negative() { Sign::Plus } else { Sign::Minus };
        Decimal::new(BigInt::from_biguint(sign, rounded(num, &den, store)?), PLACES, store)
    }

    /// What is left over, with the sign of `self`.
    pub(super) fn remainder(&self, by: &Self, store: &mut Store) -> Result<Self, NoResult> {
        if by.whole.sign() == Sign::NoSign {
            return Err(NoResult::NoNumber);
        }
        let places = self.places.max(by.places);
        let (a, b) = (self.at(places, store)?, by.at(places, store)?);
        store.pay(words(a.bits().saturating_sub(b.bits())) * words(b.bits()))?;
        Decimal::new(a % b, places, store)
    }

    pub(super) fn negated(&self, store: &mut Store) -> Result<Self, NoResult> {
        Decimal::new(-&self.whole, self.places, store)
    }

    pub(super) fn absolute(&self, store: &mut Store) -> Result<Self, NoResult> {
        Decimal::new(self.whole.magnitude().clone().into(), self.places, store)
    }

    pub(super) fn factorial(&self, store: &mut Store) -> Result<Self, NoResult> {
        // 253! is the last that Logseq has a number for
        let n = u32::try_from(self.whole.magnitude()).ok().filter(|n| *n <= 253);
        let n = n.filter(|_| self.places == 0 && !self.is_negative()).ok_or(NoResult::NoNumber)?;
        store.pay(64 * u64::from(n))?;
        Decimal::new((2..=n).fold(BigInt::from(1u32), |product, i| product * i), 0, store)
    }

    pub(super) fn root(&self, store: &mut Store) -> Result<Self, NoResult> {
        if self.is_negative() {
            return Err(NoResult::NoNumber);
        }
        // the root times 10^PLACES, rounded, is (isqrt(4 x 10^(2 PLACES)) + 1) / 2
        let mut four = self.whole.magnitude() << 2u32;
        let shift = i64::from(2 * PLACES) - i64::from(self.places);
        let factor = ten(shift.unsigned_abs() as u32, store)?;
        store.pay(words(four.bits()) * words(factor.bits()))?;
        if shift < 0 {
            four /= factor;
        } else {
            four *= factor;
        }
        let size = words(four.bits());
        store.pay(2 * size * size + 500)?;
        Decimal::new(((four.sqrt() + 1u32) >> 1u32).into(), PLACES, store)
    }

    pub(super) fn power(&self, exponent: &Self, store: &mut Store) -> Result<Self, NoResult> {
        if exponent.places > 0 {
            let (x, y) = (self.float(store)?, exponent.float(store)?);
            return Decimal::from_float(x.powf(y), store);
        }
        let power = self.whole_power(exponent.whole.magnitude(), store)?;
        if exponent.is_negative() {
            return Decimal::from_u32(1, store)?.divided(&power, store);
        }
        Ok(power)
    }

    fn whole_power(&self, n: &BigUint, store: &mut Store) -> Result<Self, NoResult> {
        // 0, 1 and -1 stay short however high the power
        if self.whole.sign() == Sign::NoSign {
            return Decimal::from_u32(u32::from(n.bits() == 0), store);
        }
        if self.places == 0 && self.whole.bits() == 1 {
            let one = Decimal::from_u32(1, store)?;
            return if self.is_negative() && n.bit(0) { one.negated(store) } else { Ok(one) };
        }
        let n = u32::try_from(n).ok().filter(|n| u64::from(*n) <= BITS).ok_or(NoResult::TooLarge)?;
        // before it is computed: the places it will have, and bits it will have at least
        let places = u64::from(self.places) * u64::from(n);
        if places > u64::from(DIGITS) || (self.whole.bits() - 1) * u64::from(n) >= BITS {
            return Err(NoResult::TooLarge);
        }
        let size = words(self.whole.bits() * u64::from(n));
        store.pay(size * size)?;
        Decimal::new(self.whole.pow(n), places as u32, store)
    }
}
