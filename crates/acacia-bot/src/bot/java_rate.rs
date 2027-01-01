//! The server's tick rate (`/tick rate`), which a Java client's own ticks follow.

use std::time::Duration;

use acacia_java_proto::Wire;

const NORMAL: Duration = Duration::from_millis(50);

/// The time between client ticks after a `ClientboundTickingStatePacket` (`Minecraft.getTickTargetMillis`): a slower
/// server slows the client, a faster or frozen one doesn't change it.
pub(super) fn tick_period(mut body: &[u8]) -> Duration {
    match (f32::read(&mut body), bool::read(&mut body)) {
        (Ok(rate), Ok(false)) => NORMAL.max(Duration::from_nanos((1e9 / f64::from(rate.max(1.0))) as u64)),
        _ => NORMAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_slower_server_changes_the_clients_ticks() {
        let period = |rate: f32, frozen: bool| tick_period(&[&rate.to_be_bytes()[..], &[u8::from(frozen)]].concat());
        assert_eq!(period(10.0, false), Duration::from_millis(100));
        assert_eq!(period(0.1, false), Duration::from_secs(1));
        assert_eq!((period(40.0, false), period(20.0, false), period(5.0, true)), (NORMAL, NORMAL, NORMAL));
    }
}
