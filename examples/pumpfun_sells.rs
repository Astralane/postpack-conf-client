use anyhow::Context;
use astralane_preconf_client::{Client, Config, Error, Event, Interests, Preconf, Pubkey, pubkey};

const PUMP_FUN: Pubkey = pubkey!("6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P");
const SELL: [u8; 8] = 0x33e685a4017f83ad_u64.to_be_bytes();
const SELL_V2: [u8; 8] = 0x5df6823ce7e940b2_u64.to_be_bytes();
const SELL_V3: [u8; 8] = 0x1c92de7726c469d5_u64.to_be_bytes();
const UNITS_PER_TOKEN: u64 = 1_000_000;

const SELLS_OF_10M_TOKENS: &str = r#"{"any_instruction":{"and":[
    {"program_id_is":"6EF8rrecthR5Dkzon8Nwu78hRvfCKubJ14M5uBEwF6P"},
    {"or":[
        {"discriminator":{"offset":0,"bytes":"33e685a4017f83ad"}},
        {"discriminator":{"offset":0,"bytes":"5df6823ce7e940b2"}},
        {"discriminator":{"offset":0,"bytes":"1c92de7726c469d5"}}
    ]},
    {"data_slice":{"offset":8,"kind":"u64_le","op":"ge","value":10000000000000}}
]}}"#;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let endpoint = std::env::var("PRECONF_ENDPOINT").context("set PRECONF_ENDPOINT")?;
    let token = std::env::var("PRECONF_TOKEN").context("set PRECONF_TOKEN")?;

    let mut client = Client::connect(Config::new(endpoint, token)).await?;
    let interests = Interests::new().predicate(SELLS_OF_10M_TOKENS);
    let mut stream = client.subscribe(interests).await?;

    while let Some(event) = stream.next().await? {
        let Event::Preconf(tx) = event else { continue };
        for amount in sold(&tx)? {
            println!(
                "slot={} index={:?} expected_to_fail={:?} tokens={} signature={}",
                tx.slot,
                tx.execution_index,
                tx.expected_to_fail,
                amount / UNITS_PER_TOKEN,
                tx.signature()
            );
        }
    }
    Ok(())
}

fn sold(tx: &Preconf) -> Result<Vec<u64>, Error> {
    let transaction = tx.transaction()?;
    let keys = transaction.message.static_account_keys();
    Ok(transaction
        .message
        .instructions()
        .iter()
        .filter(|instruction| {
            keys.get(usize::from(instruction.program_id_index)) == Some(&PUMP_FUN)
        })
        .filter_map(|instruction| {
            let (code, arguments) = instruction.data.split_first_chunk()?;
            let amount = arguments.first_chunk()?;
            [SELL, SELL_V2, SELL_V3]
                .contains(code)
                .then(|| u64::from_le_bytes(*amount))
        })
        .collect())
}
