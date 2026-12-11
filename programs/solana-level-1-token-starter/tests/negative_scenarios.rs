//! Required negative scenarios: zero amount, wrong authority, a different
//! mint and identical source/destination. Each test checks the exact error
//! and that balances and supply stay unchanged.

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

// --- zero amount -----------------------------------------------------------

#[test]
fn mint_zero_amount_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f.env.mint_tokens(&f.authority, &f.mint, &f.bob_ata, 0);
    assert_anchor_error(result, ERR_AMOUNT_MUST_BE_POSITIVE);
    assert_unchanged(&f);
}

#[test]
fn transfer_zero_amount_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f
        .env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.bob_ata, 0);
    assert_anchor_error(result, ERR_AMOUNT_MUST_BE_POSITIVE);
    assert_unchanged(&f);
}

// --- wrong authority -------------------------------------------------------

#[test]
fn mint_with_wrong_authority_is_rejected() {
    let mut f = funded(INITIAL);
    let impostor = Keypair::new();
    let result = f.env.mint_tokens(&impostor, &f.mint, &f.bob_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintMintMintAuthority));
    assert_unchanged(&f);
}

#[test]
fn transfer_signed_by_non_owner_is_rejected() {
    let mut f = funded(INITIAL);
    // Bob tries to move Alice's tokens to himself.
    let result = f
        .env
        .transfer_tokens(&f.bob, &f.mint, &f.alice_ata, &f.bob_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenOwner));
    assert_unchanged(&f);
}

#[test]
fn mint_authority_cannot_move_holder_tokens() {
    let mut f = funded(INITIAL);
    // The mint authority is not the owner of Alice's account.
    let result = f
        .env
        .transfer_tokens(&f.authority, &f.mint, &f.alice_ata, &f.bob_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenOwner));
    assert_unchanged(&f);
}

#[test]
fn authority_must_sign() {
    // Correct authority pubkey, but the transaction is not signed by it.
    let mut f = funded(INITIAL);
    let mut ix = mint_tokens_ix(&f.authority.pubkey(), &f.mint, &f.bob_ata, 500);
    for meta in ix.accounts.iter_mut() {
        if meta.pubkey == f.authority.pubkey() {
            meta.is_signer = false;
        }
    }
    let result = f.env.send(ix, &[]);
    assert_anchor_error(result, anchor_code(ErrorCode::AccountNotSigner));
    assert_unchanged(&f);
}

// --- different mint --------------------------------------------------------

#[test]
fn mint_to_account_of_other_mint_is_rejected() {
    let mut f = funded(INITIAL);
    let other_mint = f.env.create_mint(&f.authority);
    let bob_other = f.env.create_token_account(&f.bob.pubkey(), &other_mint);

    // Authority is valid for `f.mint`, but the destination holds `other_mint`.
    let result = f.env.mint_tokens(&f.authority, &f.mint, &bob_other, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenMint));
    assert_unchanged(&f);
    assert_eq!(f.env.balance(&bob_other), 0);
    assert_eq!(f.env.supply(&other_mint), 0);
}

#[test]
fn transfer_to_account_of_other_mint_is_rejected() {
    let mut f = funded(INITIAL);
    let other_mint = f.env.create_mint(&f.authority);
    let bob_other = f.env.create_token_account(&f.bob.pubkey(), &other_mint);

    let result = f
        .env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &bob_other, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenMint));
    assert_unchanged(&f);
    assert_eq!(f.env.balance(&bob_other), 0);
}

#[test]
fn transfer_with_mismatched_mint_account_is_rejected() {
    let mut f = funded(INITIAL);
    // Both token accounts hold `f.mint`, but a different mint is passed.
    let other_mint = f.env.create_mint(&f.authority);

    let result = f
        .env
        .transfer_tokens(&f.alice, &other_mint, &f.alice_ata, &f.bob_ata, 500);
    assert_anchor_error(result, anchor_code(ErrorCode::ConstraintTokenMint));
    assert_unchanged(&f);
}

// --- identical source / destination -------------------------------------

#[test]
fn transfer_to_same_account_is_rejected() {
    let mut f = funded(INITIAL);
    let result = f
        .env
        .transfer_tokens(&f.alice, &f.mint, &f.alice_ata, &f.alice_ata, 500);
    // Anchor 1.x rejects the same writable account passed twice before the
    // program's own `source != destination` constraint runs, so the error is
    // `ConstraintDuplicateMutableAccount` (2040), not `SourceEqualsDestination`
    // (6001). The custom constraint stays in the program as defense in depth.
    assert_anchor_error(
        result,
        anchor_code(ErrorCode::ConstraintDuplicateMutableAccount),
    );
    assert_unchanged(&f);
}
