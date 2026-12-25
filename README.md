# astralane-preconf-client

Subscriber for Astralane's preconfirmation and post-pack relays: transactions streamed by the
leader that scheduled them, before the block holding them exists.

```rust
use astralane_preconf_client::{Client, Config, Event, Interests};

let mut client = Client::connect(Config::new(endpoint, token)).await?;
let mut stream = client.subscribe(Interests::all()).await?;

while let Some(event) = stream.next().await? {
    match event {
        Event::SlotStart(start) => println!("slot {} opened by {}", start.slot, start.leader),
        Event::Preconf(tx) => println!("{}", tx.signature()),
        Event::StreamReset => eprintln!("reconnected, there may be a gap"),
    }
}
```

The crate handles TLS, the `x-token` header, reconnects with resubscription, and transaction
decoding. What it deliberately does not do is hide a gap: a reconnect is reported as
`Event::StreamReset`, because the stream may have skipped messages and may repeat the current slot.

A **post-pack** feed is the same schema with less in it: transactions the leader's scheduler
committed to, and nothing else. No slot boundaries arrive. `slot` is the slot the block engine
assigned the transaction to where it reports one, and otherwise the relay's own view of the
current slot, which can trail the leader by a slot or two.

Each transaction carries what the relay knows about it, and `None` means unknown:

- `leader`: the validator that produced it.
- `execution_index`: the leader's execution order within the slot. It is not the position in the
  block, but transactions that write the same account keep their block order. Expect gaps, because
  filtered and failed transactions also have an index.
- `expected_to_fail`: whether the leader reported it as failed. Not every validator reports an
  outcome, so do not read `None` as success.

## Filters

A transaction is sent when it matches every filter you set. **With no filters you get everything,
and each transaction is charged.**

| `Interests` | Sends transactions that |
|---|---|
| `accounts`, `programs` | write any of the accounts, or reference any of the programs |
| `accounts_required` | reference all of the accounts, in any position |
| `excluded_accounts` | reference none of the accounts |
| `signers`, `excluded_signers` | are signed by any, and by none |
| `leaders`, `leader_regions` | come from one of the validators, or from a validator in one of the regions |
| `predicate` | match a JSON predicate |
| `include_votes` | also are simple votes, left out by default |
| `include_failed` | also were reported as failed, left out by default |

- Regions are `frankfurt`, `amsterdam`, `london`, `dublin`, `new_york`, `salt_lake_city`,
  `singapore` and `tokyo`. A validator without a known region matches none. A relay only filters
  the transactions it receives itself, so connect to the relay nearest to the region.
- The `include` options only add candidates, the other filters still apply to them. Transactions
  with an unknown outcome are always sent.
- An account behind a lookup table the relay has not loaded never matches a filter, and never
  excludes a transaction. Signers are not affected.

The predicate is JSON for
[transaction-predicate-matcher](https://github.com/Astralane/transaction-predicate-matcher)
([schema](https://github.com/Astralane/transaction-predicate-matcher/blob/master/docs/schema_v1.md)).
It tests instruction data, accounts at a position, fees and more, on top-level instructions only
and without `decoded_name`. Pump.fun sells of 1M to 10M tokens, from validators in Frankfurt:

```rust
let interests = Interests::new()
    .leader_regions(["frankfurt"])
    .predicate(r#"{"any_instruction":{"and":[
        {"program_id_is":"6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"},
        {"discriminator":{"offset":0,"bytes":"33e685a4017f83ad"}},
        {"data_slice":{"offset":8,"kind":"u64_le","op":"ge","value":1000000000000}},
        {"data_slice":{"offset":8,"kind":"u64_le","op":"le","value":10000000000000}}
    ]}}"#);
```

Default limits for each token, on each relay:

- 50,000 pubkeys across all lists, 64 regions, and 4 MiB for the whole request.
- A predicate of 64 KiB with a cost of 256. Each node costs 1, except `account_contains`,
  `writable_account_contains`, `readonly_account_contains` and `ix_account_contains`, which cost 4,
  and `data_contains`, which costs 16.
- 5 open connections, and 120 new connections per minute.

A filter the relay refuses ends the stream with `Error::InvalidInterest`, which says why.

## Example

Run it against a relay:

```sh
PRECONF_TOKEN=<your access token> cargo run --example subscribe
```

Or keep the settings in a `.env` file: copy `.env.example` to `.env` and fill it in. Besides the
endpoint and token it takes `PRECONF_ACCOUNTS`, `PRECONF_PROGRAMS`, `PRECONF_EXCLUDED_ACCOUNTS`,
`PRECONF_SIGNERS`, `PRECONF_EXCLUDED_SIGNERS`, `PRECONF_REQUIRED_ACCOUNTS` and `PRECONF_LEADERS`,
comma separated pubkeys to filter on, `PRECONF_LEADER_REGIONS`, `PRECONF_INCLUDE_VOTES`,
`PRECONF_INCLUDE_FAILED` and `PRECONF_PREDICATE`.

The example is meant to be left running. Every 15 seconds it logs how many transactions arrived,
to the console and to a daily file under `logs/` (`PRECONF_LOG_DIR`). `RUST_LOG=debug` logs each
transaction as well.

Access is granted per token. What the stream contains, how filtering works and what the errors
mean are documented in the preconfirmations guide.