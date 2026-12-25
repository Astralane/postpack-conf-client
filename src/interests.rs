use bytes::Bytes;
use solana_pubkey::Pubkey;

use crate::proto::SubscribePreconfsRequest;

/// Filters for what the relay sends. Nothing set means everything.
#[derive(Debug, Clone, Default)]
pub struct Interests {
    accounts: Vec<Pubkey>,
    programs: Vec<Pubkey>,
    excluded_accounts: Vec<Pubkey>,
    signers: Vec<Pubkey>,
    excluded_signers: Vec<Pubkey>,
    accounts_required: Vec<Pubkey>,
    leaders: Vec<Pubkey>,
    leader_regions: Vec<String>,
    include_votes: bool,
    include_failed: bool,
    predicate: String,
}

impl Interests {
    /// Everything the relay is willing to send you.
    pub fn all() -> Self {
        Self::default()
    }

    /// An empty builder, which is [`all`](Self::all) until something is added to it.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds accounts, matched only when a transaction can write them. A program id here
    /// matches almost nothing; pass it to [`programs`](Self::programs) instead.
    pub fn accounts(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.accounts.extend(keys);
        self
    }

    /// Adds programs, matched in any account position, writable or not.
    pub fn programs(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.programs.extend(keys);
        self
    }

    pub fn excluded_accounts(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.excluded_accounts.extend(keys);
        self
    }

    pub fn signers(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.signers.extend(keys);
        self
    }

    pub fn excluded_signers(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.excluded_signers.extend(keys);
        self
    }

    pub fn accounts_required(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.accounts_required.extend(keys);
        self
    }

    pub fn leaders(mut self, keys: impl IntoIterator<Item = Pubkey>) -> Self {
        self.leaders.extend(keys);
        self
    }

    pub fn leader_regions(mut self, regions: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.leader_regions
            .extend(regions.into_iter().map(Into::into));
        self
    }

    pub fn include_votes(mut self, include: bool) -> Self {
        self.include_votes = include;
        self
    }

    pub fn include_failed(mut self, include: bool) -> Self {
        self.include_failed = include;
        self
    }

    pub fn predicate(mut self, json: impl Into<String>) -> Self {
        self.predicate = json.into();
        self
    }

    pub(crate) fn request(&self) -> SubscribePreconfsRequest {
        SubscribePreconfsRequest {
            accounts_of_interest: encode(&self.accounts),
            programs_of_interest: encode(&self.programs),
            excluded_accounts: encode(&self.excluded_accounts),
            signers: encode(&self.signers),
            excluded_signers: encode(&self.excluded_signers),
            accounts_required: encode(&self.accounts_required),
            leaders: encode(&self.leaders),
            leader_regions: self.leader_regions.clone(),
            include_votes: self.include_votes,
            include_failed: self.include_failed,
            predicate: self.predicate.clone(),
        }
    }
}

fn encode(keys: &[Pubkey]) -> Vec<Bytes> {
    keys.iter()
        .map(|key| Bytes::copy_from_slice(key.as_ref()))
        .collect()
}
