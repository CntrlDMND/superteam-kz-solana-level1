//! `mint_tokens`: the recipient balance and the total supply grow by exactly
//! the minted amount.

mod common;

use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

const AMOUNT: u64 = 1_500_000; // 1.5 tokens with 6 decimals

#[test]
fn mints_to_recipient_and_increases_supply() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let owner = Keypair::new();
    let destination = env.create_token_account(&owner.pubkey(), &mint);

    let balance_before = env.balance(&destination);
    let supply_before = env.supply(&mint);
    assert_eq!((balance_before, supply_before), (0, 0));

    env.mint_tokens(&authority, &mint, &destination, AMOUNT)
        .expect("mint_tokens must succeed");

    assert_eq!(env.balance(&destination), balance_before + AMOUNT);
    assert_eq!(env.supply(&mint), supply_before + AMOUNT);
    // Minting does not change who owns the account or which mint it holds.
    let state = env.token_state(&destination);
    assert_eq!(state.owner, owner.pubkey());
    assert_eq!(state.mint, mint);
}

#[test]
fn repeated_mints_accumulate() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let owner = Keypair::new();
    let destination = env.create_token_account(&owner.pubkey(), &mint);

    env.mint_tokens(&authority, &mint, &destination, AMOUNT)
        .unwrap();
    env.mint_tokens(&authority, &mint, &destination, AMOUNT)
        .unwrap();
    env.mint_tokens(&authority, &mint, &destination, 1).unwrap();

    assert_eq!(env.balance(&destination), 2 * AMOUNT + 1);
    assert_eq!(env.supply(&mint), 2 * AMOUNT + 1);
}

#[test]
fn supply_equals_sum_of_balances_across_recipients() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let alice = env.create_token_account(&Keypair::new().pubkey(), &mint);
    let bob = env.create_token_account(&Keypair::new().pubkey(), &mint);

    env.mint_tokens(&authority, &mint, &alice, 700).unwrap();
    env.mint_tokens(&authority, &mint, &bob, 300).unwrap();

    assert_eq!(env.balance(&alice), 700);
    assert_eq!(env.balance(&bob), 300);
    assert_eq!(env.supply(&mint), 1_000);
}
