//! `burn_tokens`: burning through `burn_checked` decreases the holder balance
//! and the mint supply by the same amount; every rejected burn leaves balances
//! and supply exactly as they were.

mod common;

use anchor_lang::error::ErrorCode;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

const INITIAL: u64 = 1_000_000;

/// Asserts Alice/Bob balances and supply are still at their fixture values.
fn assert_unchanged(f: &Funded) {
    assert_eq!(
        f.env.balance(&f.alice_ata),
        INITIAL,
        "alice balance changed"
    );
    assert_eq!(f.env.balance(&f.bob_ata), 0, "bob balance changed");
    assert_eq!(f.env.supply(&f.mint), INITIAL, "supply changed");
}

// ---------------------------------------------------------------------------
// Positive
// ---------------------------------------------------------------------------

#[test]
fn burn_decreases_balance_and_supply_by_same_amount() {
    let mut f = funded(INITIAL);
    let amount = 250_000;

    let balance_before = f.env.balance(&f.alice_ata);
    let supply_before = f.env.supply(&f.mint);

    f.env
        .burn_tokens(&f.alice, &f.mint, &f.alice_ata, amount)
        .expect("burn_tokens must succeed");

    let balance_after = f.env.balance(&f.alice_ata);
    let supply_after = f.env.supply(&f.mint);
    assert_eq!(balance_before - balance_after, amount);
    assert_eq!(supply_before - supply_after, amount);
    assert_eq!(balance_after, 750_000);
    assert_eq!(supply_after, 750_000);

    // Token account and mint metadata are untouched by the burn.
    let account = f.env.token_state(&f.alice_ata);
    assert_eq!(account.mint, f.mint);
    assert_eq!(account.owner, f.alice.pubkey());
    assert_eq!(f.env.account_owner(&f.alice_ata), token_program());
    assert_eq!(f.env.mint_state(&f.mint).decimals, DECIMALS);
    assert_eq!(f.env.balance(&f.bob_ata), 0);
}

#[test]
fn burn_entire_balance_leaves_zero() {
    let mut f = funded(INITIAL);
    f.env
        .burn_tokens(&f.alice, &f.mint, &f.alice_ata, INITIAL)
        .expect("burning the full balance must succeed");
    assert_eq!(f.env.balance(&f.alice_ata), 0);
    assert_eq!(f.env.supply(&f.mint), 0);
}

#[test]
fn repeated_burns_accumulate() {
    let mut f = funded(INITIAL);
    for amount in [1, 99, 100_000] {
        f.env
            .burn_tokens(&f.alice, &f.mint, &f.alice_ata, amount)
            .expect("burn_tokens must succeed");
    }
    let burned = 1 + 99 + 100_000;
    assert_eq!(f.env.balance(&f.alice_ata), INITIAL - burned);
    assert_eq!(f.env.supply(&f.mint), INITIAL - burned);
}

#[test]
fn burn_only_touches_burner_account() {
    let mut f = funded(INITIAL);
    f.env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, 400_000)
        .expect("transfer must succeed");

    f.env
        .burn_tokens(&f.bob, &f.mint, &f.bob_ata, 150_000)
        .expect("bob burns his own tokens");

    assert_eq!(f.env.balance(&f.alice_ata), 600_000);
    assert_eq!(f.env.balance(&f.bob_ata), 250_000);
    assert_eq!(f.env.supply(&f.mint), 850_000);
    assert_eq!(
        f.env.supply(&f.mint),
        f.env.balance(&f.alice_ata) + f.env.balance(&f.bob_ata)
    );
}

// ---------------------------------------------------------------------------
// Negative: each case checks the exact error and unchanged state
// ---------------------------------------------------------------------------

#[test]
fn burn_zero_amount_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f.env.burn_tokens(&f.alice, &f.mint, &f.alice_ata, 0);
    assert_anchor_error(result, ERR_AMOUNT_MUST_BE_POSITIVE);
    assert_unchanged(&f);
}

#[test]
fn burn_by_non_owner_is_rejected() {
    let mut f = funded(INITIAL);
    // Bob signs, but Alice owns the source account.
    let result = f.env.burn_tokens(&f.bob, &f.mint, &f.alice_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenOwner));
    assert_unchanged(&f);
}

#[test]
fn mint_authority_cannot_burn_holder_tokens() {
    let mut f = funded(INITIAL);
    // The mint authority controls supply, not other people's accounts.
    let result = f.env.burn_tokens(&f.authority, &f.mint, &f.alice_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenOwner));
    assert_unchanged(&f);
}

#[test]
fn burn_authority_must_sign() {
    let mut f = funded(INITIAL);
    let mut ix = burn_tokens_ix(&f.alice.pubkey(), &f.mint, &f.alice_ata, 500);
    for meta in ix.accounts.iter_mut() {
        if meta.pubkey == f.alice.pubkey() {
            meta.is_signer = false;
        }
    }
    let result = f.env.send(ix, &[]);
    assert_anchor_error(result, anchor_code(ErrorCode::AccountNotSigner));
    assert_unchanged(&f);
}

#[test]
fn burn_from_account_of_other_mint_is_rejected() {
    let mut f = funded(INITIAL);
    let other_mint = f.env.create_mint(&f.authority);
    let alice_other = f.env.create_token_account(&f.alice.pubkey(), &other_mint);
    f.env
        .mint_tokens(&f.authority, &other_mint, &alice_other, 5_000)
        .expect("mint on other mint");

    // `mint` is f.mint, but the source account holds `other_mint`.
    let result = f.env.burn_tokens(&f.alice, &f.mint, &alice_other, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenMint));
    assert_unchanged(&f);
    assert_eq!(f.env.balance(&alice_other), 5_000);
    assert_eq!(f.env.supply(&other_mint), 5_000);
}

#[test]
fn burn_with_mismatched_mint_account_is_rejected() {
    let mut f = funded(INITIAL);
    let other_mint = f.env.create_mint(&f.authority);

    // Source is Alice's account for f.mint, but another mint is passed.
    let result = f.env.burn_tokens(&f.alice, &other_mint, &f.alice_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenMint));
    assert_unchanged(&f);
    assert_eq!(f.env.supply(&other_mint), 0);
}

#[test]
fn burn_above_balance_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f
        .env
        .burn_tokens(&f.alice, &f.mint, &f.alice_ata, INITIAL + 1);
    assert_anchor_error(result, ERR_INSUFFICIENT_BALANCE);
    assert_unchanged(&f);
}

#[test]
fn burn_from_empty_account_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f.env.burn_tokens(&f.bob, &f.mint, &f.bob_ata, 1);
    assert_anchor_error(result, ERR_INSUFFICIENT_BALANCE);
    assert_unchanged(&f);
}

#[test]
fn burn_with_wrong_token_program_is_rejected() {
    let mut f = funded(INITIAL);
    // The mint lives in Token-2022; passing the legacy Token Program fails.
    let ix = burn_tokens_ix_with_program(
        &f.alice.pubkey(),
        &f.mint,
        &f.alice_ata,
        500,
        &anchor_spl::token::ID,
    );
    let result = f.env.send(ix, &[&f.alice]);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintMintTokenProgram));
    assert_unchanged(&f);
}

#[test]
fn burn_with_non_token_program_is_rejected() {
    let mut f = funded(INITIAL);
    // An arbitrary program in the token_program slot is refused by `Interface`.
    let ix = burn_tokens_ix_with_program(
        &f.alice.pubkey(),
        &f.mint,
        &f.alice_ata,
        500,
        &anchor_lang::system_program::ID,
    );
    let result = f.env.send(ix, &[&f.alice]);
    assert_anchor_error(result, anchor_code(ErrorCode::InvalidProgramId));
    assert_unchanged(&f);
}

#[test]
fn rejected_burn_does_not_block_valid_burn() {
    let mut f = funded(INITIAL);
    let result = f.env.burn_tokens(&f.bob, &f.mint, &f.alice_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenOwner));
    assert_unchanged(&f);

    f.env
        .burn_tokens(&f.alice, &f.mint, &f.alice_ata, 500)
        .expect("owner burn must still succeed");
    assert_eq!(f.env.balance(&f.alice_ata), INITIAL - 500);
    assert_eq!(f.env.supply(&f.mint), INITIAL - 500);
}
