//! Provider status primitives shared by the FinOps JSON adapter.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderStatus {
    Available,
    Partial,
    Denied,
    Unavailable,
    NotConfigured,
}
pub fn combined_status(github: ProviderStatus, cloudflare: ProviderStatus) -> ProviderStatus {
    if github == ProviderStatus::Available && cloudflare == ProviderStatus::Available {
        ProviderStatus::Available
    } else {
        ProviderStatus::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_requires_both_available() {
        assert_eq!(
            combined_status(ProviderStatus::Denied, ProviderStatus::Available),
            ProviderStatus::Partial
        );
        assert_eq!(
            combined_status(ProviderStatus::Available, ProviderStatus::Available),
            ProviderStatus::Available
        );
    }
}
