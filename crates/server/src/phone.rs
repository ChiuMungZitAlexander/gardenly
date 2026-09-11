//! 手机号。库里和接口里一律用 E.164 格式：`+` 国家码 号码，没有空格，比如 `+85291234567`。

use std::fmt;

use phonenumber::metadata::DATABASE;
use phonenumber::{Mode, PhoneNumber, Type};

/// 输入的手机号有问题
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneError {
    /// 看不懂，或者没写国家码
    Invalid,
    /// 号码本身没问题，但不是能收短信的手机号（座机、付费号码等）
    NotMobile,
}

impl fmt::Display for PhoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "手机号格式不对，请带上国家码，比如 +852 9123 4567",
            Self::NotMobile => "这个号码收不了短信，请换一个手机号",
        })
    }
}

impl std::error::Error for PhoneError {}

/// 把用户输入的号码统一成 E.164。允许空格、横线和括号，必须带 `+` 和国家码，不能有分机号。
///
/// 这里只看格式，不判断号码是否真的存在：测试账号可以用虚构的号码。
/// 真要发短信之前再用 [`can_receive_sms`] 检查。
pub fn normalize(input: &str) -> Result<String, PhoneError> {
    let number = parse(input)?;
    let e164 = number.format().mode(Mode::E164).to_string();
    // 和 accounts.phone 的 CHECK 一致：+ 加 6 到 15 位数字，不以 0 开头
    let digits = &e164[1..];
    let shape_ok = e164.starts_with('+')
        && (6..=15).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0');
    if shape_ok {
        Ok(e164)
    } else {
        Err(PhoneError::Invalid)
    }
}

/// 号码是否真实有效、而且是手机号。座机、付费号码、虚构号码都不行，
/// 避免有人用这些号码刷短信费。
pub fn can_receive_sms(e164: &str) -> bool {
    parse(e164).is_ok_and(|n| {
        n.is_valid()
            && matches!(
                n.number_type(&DATABASE),
                Type::Mobile | Type::FixedLineOrMobile
            )
    })
}

/// 第一次解析要加载号码库（调试版要几百毫秒），服务启动时先加载好。
pub fn warm_up() {
    let _ = can_receive_sms("+85291234567");
}

fn parse(input: &str) -> Result<PhoneNumber, PhoneError> {
    let input = input.trim();
    if !input.starts_with('+') && !input.starts_with('＋') {
        return Err(PhoneError::Invalid);
    }
    let number = phonenumber::parse(None, input).map_err(|_| PhoneError::Invalid)?;
    if number.extension().is_some() {
        return Err(PhoneError::Invalid);
    }
    Ok(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_e164() {
        for (input, want) in [
            ("+85291234567", "+85291234567"),
            ("+852 9123 4567", "+85291234567"),
            (" +1 (415) 555-2671 ", "+14155552671"),
            ("+86 138-0013-8000", "+8613800138000"),
            ("+1 555 010 0100", "+15550100100"),
            ("＋852 9123 4567", "+85291234567"),
        ] {
            assert_eq!(normalize(input).as_deref(), Ok(want), "{input}");
        }
    }

    #[test]
    fn a_country_code_is_required() {
        for input in [
            "91234567",
            "85291234567",
            "0091234567",
            "",
            "+",
            "abc",
            "+999 1234",
        ] {
            assert_eq!(normalize(input), Err(PhoneError::Invalid), "{input:?}");
        }
    }

    #[test]
    fn extensions_are_rejected() {
        assert_eq!(
            normalize("+852 9123 4567 ext. 12"),
            Err(PhoneError::Invalid)
        );
    }

    #[test]
    fn only_real_mobile_numbers_get_sms() {
        assert!(can_receive_sms("+85291234567")); // 香港手机
        assert!(can_receive_sms("+14155552671")); // 美国号码不分手机和座机
        assert!(can_receive_sms("+8613800138000"));
        assert!(!can_receive_sms("+85221234567")); // 香港座机
        assert!(!can_receive_sms("+449098790879")); // 英国付费号码
        assert!(!can_receive_sms("+15550100100")); // 虚构号码
        assert!(!can_receive_sms("not a number"));
    }
}
