use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agave_transaction_view::transaction_view::SanitizedTransactionView;
use bytes::Bytes;
use solana_pubkey::Pubkey;
use solana_signature::Signature;
use solana_transaction::versioned::VersionedTransaction;

use crate::error::Error;
use crate::proto::PreconfStreamMessage;
use crate::proto::preconf_stream_message::Message;

const V1_PREFIX: u8 = 0x81;
const SIGNATURE_BYTES: usize = 64;

/// A post-pack feed sends [`Event::Preconf`] only: it carries transactions the scheduler
/// committed to.
#[derive(Debug, Clone)]
pub enum Event {
    SlotStart(SlotStart),
    Preconf(Preconf),
    /// The connection was re-established. Messages may have been missed, and the
    /// current slot may repeat.
    StreamReset,
}

#[derive(Debug, Clone)]
pub struct SlotStart {
    pub slot: u64,
    pub leader: Pubkey,
    /// The leader's own clock, not synchronised with yours. `None` when that leader
    /// announces no slot boundary and the relay derived this one from the first
    /// transaction of the slot.
    pub timestamp: Option<SystemTime>,
}

#[derive(Debug, Clone)]
pub struct Preconf {
    pub slot: u64,
    /// The raw signed transaction, exactly as the leader executed it.
    pub data: Bytes,
    pub leader: Option<Pubkey>,
    pub execution_index: Option<u64>,
    pub expected_to_fail: Option<bool>,
}

impl Preconf {
    /// Read straight out of the payload, no deserialization. The relay does not
    /// forward transactions it failed to parse, so this does not fail in practice.
    pub fn signature(&self) -> Signature {
        first_signature(&self.data).map_or_else(Signature::default, Signature::from)
    }

    /// Zero copy access to accounts and instructions, borrowed from `data`.
    pub fn view(&self) -> Result<SanitizedTransactionView<&[u8]>, Error> {
        SanitizedTransactionView::try_new_sanitized(self.data.as_ref(), true)
            .map_err(|_| Error::Decode)
    }

    pub fn transaction(&self) -> Result<VersionedTransaction, Error> {
        wincode::deserialize(self.data.as_ref()).map_err(|_| Error::Decode)
    }
}

fn first_signature(transaction: &[u8]) -> Option<[u8; SIGNATURE_BYTES]> {
    let start = match transaction {
        [V1_PREFIX, signatures, ..] => transaction
            .len()
            .checked_sub(usize::from(*signatures) * SIGNATURE_BYTES)?,
        _ => 1,
    };
    transaction.get(start..)?.first_chunk().copied()
}

impl Event {
    /// `None` for a message this client cannot represent; the caller skips it.
    pub(crate) fn from_message(message: PreconfStreamMessage) -> Option<Self> {
        match message.message? {
            Message::ValidatorSlotStart(start) => {
                Some(Self::SlotStart(SlotStart {
                    slot: start.slot,
                    leader: Pubkey::try_from(start.leader_address.as_ref()).ok()?,
                    // Zero is how the relay reports a boundary it synthesised.
                    timestamp: (start.server_side_timestamp != 0)
                        .then(|| UNIX_EPOCH + Duration::from_nanos(start.server_side_timestamp)),
                }))
            }

            Message::Preconf(preconf) => Some(Self::Preconf(Preconf {
                slot: preconf.slot,
                data: preconf.data,
                leader: Pubkey::try_from(preconf.leader.as_ref()).ok(),
                execution_index: preconf.execution_index,
                expected_to_fail: preconf.expected_to_fail,
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{self, ValidatorSlotStart};

    fn preconf(data: Vec<u8>) -> Preconf {
        Preconf {
            slot: 1,
            data: Bytes::from(data),
            leader: None,
            execution_index: None,
            expected_to_fail: None,
        }
    }

    #[test]
    fn a_preconf_keeps_the_slot_it_arrived_with() {
        let message = PreconfStreamMessage {
            message: Some(Message::Preconf(proto::Preconf {
                slot: 9,
                data: Bytes::from_static(b"transaction"),
                leader: Bytes::new(),
                ..Default::default()
            })),
        };
        match Event::from_message(message) {
            Some(Event::Preconf(preconf)) => {
                assert_eq!(preconf.slot, 9);
                assert!(preconf.leader.is_none());
                assert_eq!(preconf.execution_index, None);
                assert_eq!(preconf.expected_to_fail, None);
            }
            _ => panic!("expected a preconf"),
        }
    }

    #[test]
    fn a_preconf_carries_what_the_relay_knows_about_it() {
        let message = PreconfStreamMessage {
            message: Some(Message::Preconf(proto::Preconf {
                slot: 9,
                data: Bytes::from_static(b"transaction"),
                leader: Bytes::copy_from_slice(&[7u8; 32]),
                execution_index: Some(0),
                expected_to_fail: Some(false),
            })),
        };
        match Event::from_message(message) {
            Some(Event::Preconf(preconf)) => {
                assert_eq!(preconf.leader, Some(Pubkey::from([7u8; 32])));
                assert_eq!(preconf.execution_index, Some(0));
                assert_eq!(preconf.expected_to_fail, Some(false));
            }
            _ => panic!("expected a preconf"),
        }
    }

    #[test]
    fn signature_comes_from_the_payload_and_survives_a_truncated_one() {
        let mut data = vec![1];
        data.extend([7u8; 64]);
        data.extend([9u8; 32]);
        assert_eq!(preconf(data).signature(), Signature::from([7u8; 64]));

        assert_eq!(preconf(vec![1, 2, 3]).signature(), Signature::default());
    }

    #[test]
    fn every_transaction_version_decodes() {
        let signature = [7u8; 64];
        let (payer, program, blockhash) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        let legacy = [
            &[1][..],
            &signature,
            &[1, 0, 1, 2],
            &payer,
            &program,
            &blockhash,
            &[1, 1, 0, 1, 9],
        ]
        .concat();
        let instruction = [9u8; 1500];
        let v1 = [
            &[0x81, 1, 0, 1, 0, 0, 0, 0][..],
            &blockhash,
            &[1, 2],
            &payer,
            &program,
            &[1, 0],
            &1500u16.to_le_bytes(),
            &instruction,
            &signature,
        ]
        .concat();

        for (data, instruction) in [(legacy, &[9u8][..]), (v1, &instruction)] {
            let preconf = preconf(data);
            let transaction = preconf.transaction().unwrap();
            assert_eq!(transaction.signatures, [Signature::from(signature)]);
            assert_eq!(transaction.message.instructions()[0].data, instruction);
            assert_eq!(preconf.view().unwrap().signatures(), transaction.signatures);
            assert_eq!(preconf.signature(), transaction.signatures[0]);
        }
    }

    #[test]
    fn a_zero_timestamp_reads_as_no_leader_clock() {
        let slot_start = |timestamp| PreconfStreamMessage {
            message: Some(Message::ValidatorSlotStart(ValidatorSlotStart {
                leader_address: Bytes::copy_from_slice(&[7u8; 32]),
                slot: 4,
                server_side_timestamp: timestamp,
            })),
        };
        let timestamp = |message| match Event::from_message(message) {
            Some(Event::SlotStart(start)) => start.timestamp,
            _ => panic!("expected a slot start"),
        };

        assert!(timestamp(slot_start(0)).is_none());
        assert!(timestamp(slot_start(1_700_000_000_000_000_000)).is_some());
    }

    #[test]
    fn slot_start_with_an_unusable_leader_is_skipped() {
        let message = PreconfStreamMessage {
            message: Some(Message::ValidatorSlotStart(ValidatorSlotStart {
                leader_address: Bytes::from_static(&[1, 2, 3]),
                slot: 4,
                server_side_timestamp: 5,
            })),
        };
        assert!(Event::from_message(message).is_none());

        let empty = PreconfStreamMessage { message: None };
        assert!(Event::from_message(empty).is_none());
    }
}
