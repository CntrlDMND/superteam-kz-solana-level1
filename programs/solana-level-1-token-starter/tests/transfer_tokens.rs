//! `transfer_tokens`: tokens move from source to destination via
//! `transfer_checked`; the total supply is unchanged.

mod common;

use common::*;

const INITIAL: u64 = 5_000_000;
const AMOUNT: u64 = 1_250_000;

#[test]
fn moves_tokens_between_accounts_without_changing_supply() {
    let mut f = funded(INITIAL);
    let supply_before = f.env.supply(&f.mint);
    assert_eq!(supply_before, INITIAL);
    assert_eq!(f.env.balance(&f.alice_ata), INITIAL);
    assert_eq!(f.env.balance(&f.bob_ata), 0);

    f.env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, AMOUNT)
        .expect("transfer_tokens must succeed");

    assert_eq!(
        f.env.balance(&f.alice_ata),
        INITIAL - AMOUNT,
        "source balance"
    );
    assert_eq!(f.env.balance(&f.bob_ata), AMOUNT, "destination balance");
    assert_eq!(
        f.env.supply(&f.mint),
        supply_before,
        "supply must not change"
    );
}

#[test]
fn transfers_entire_balance() {
    let mut f = funded(INITIAL);
    f.env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, INITIAL)
        .expect("transferring the full balance must succeed");

    assert_eq!(f.env.balance(&f.alice_ata), 0);
    assert_eq!(f.env.balance(&f.bob_ata), INITIAL);
    assert_eq!(f.env.supply(&f.mint), INITIAL);
}

#[test]
fn transfers_back_and_forth() {
    let mut f = funded(INITIAL);
    f.env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, AMOUNT)
        .unwrap();
    f.env
        .transfer_tokens(&f.bob, &f.mint, &f.bob_ata, &f.alice_ata, 250_000)
        .unwrap();

    assert_eq!(f.env.balance(&f.alice_ata), INITIAL - AMOUNT + 250_000);
    assert_eq!(f.env.balance(&f.bob_ata), AMOUNT - 250_000);
    assert_eq!(
        f.env.balance(&f.alice_ata) + f.env.balance(&f.bob_ata),
        f.env.supply(&f.mint),
        "balances must add up to supply"
    );
}

#[test]
fn transfer_above_balance_fails_and_changes_nothing() {
    let mut f = funded(INITIAL);
    let result = f
        .env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, INITIAL + 1);
    assert!(result.is_err(), "Token-2022 must reject insufficient funds");

    assert_eq!(f.env.balance(&f.alice_ata), INITIAL);
    assert_eq!(f.env.balance(&f.bob_ata), 0);
    assert_eq!(f.env.supply(&f.mint), INITIAL);
}
