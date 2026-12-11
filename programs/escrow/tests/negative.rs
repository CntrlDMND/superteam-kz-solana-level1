//! Negative LiteSVM tests: one group per forbidden class from the task.
//! Every test checks the exact error and that all deal accounts (state,
//! vault, both wallets, both token accounts, mint) are byte-for-byte
//! unchanged after the failed transaction.

mod common;

use anchor_lang::error::ErrorCode;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// Runs `action`, asserts it failed with `code` and changed nothing.
fn assert_rejected(deal: &mut Deal, code: u32, action: impl FnOnce(&mut Deal) -> TxResult) {
    let before = deal.snapshot();
    let result = action(deal);
    assert_anchor_error(result, code);
    assert_eq!(deal.snapshot(), before, "state changed after a failure");
}

// --- zero amount -----------------------------------------------------------

#[test]
fn initialize_with_zero_amount_is_rejected() {
    let mut deal = Deal::new();
    deal.amount = 0;
    assert_rejected(&mut deal, ERR_AMOUNT_MUST_BE_POSITIVE, |d| d.initialize());
    assert!(!deal.env.exists(&deal.escrow));
}

#[test]
fn initialize_with_sender_as_receiver_is_rejected() {
    let mut deal = Deal::new();
    let mut accounts = deal.init_accounts();
    accounts.receiver = deal.sender.pubkey();
    let ix = initialize_ix(&accounts, DEAL_ID, DEAL_AMOUNT);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, ERR_RECEIVER_IS_SENDER, |d| {
        d.env.send(ix, &[&sender])
    });
}

// --- repeated deal_id ------------------------------------------------------

#[test]
fn initialize_same_deal_id_twice_is_rejected() {
    let mut deal = Deal::created();
    let before = deal.snapshot();
    assert_account_already_in_use(deal.initialize());
    assert_eq!(deal.snapshot(), before);
}

#[test]
fn initialize_same_deal_id_over_funded_deal_is_rejected() {
    let mut deal = Deal::funded();
    let before = deal.snapshot();
    assert_account_already_in_use(deal.initialize());
    assert_eq!(deal.snapshot(), before);
    assert_eq!(deal.env.balance(&deal.vault), DEAL_AMOUNT);
}

// --- repeated completion and wrong status ----------------------------------

#[test]
fn deposit_twice_is_rejected() {
    let mut deal = Deal::funded();
    assert_rejected(&mut deal, ERR_DEAL_NOT_CREATED, |d| d.deposit());
}

#[test]
fn release_before_deposit_is_rejected() {
    let mut deal = Deal::created();
    assert_rejected(&mut deal, ERR_DEAL_NOT_FUNDED, |d| d.release());
}

#[test]
fn release_twice_is_rejected() {
    let mut deal = Deal::funded();
    deal.release().expect("first release");
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::AccountNotInitialized),
        |d| d.release(),
    );
    assert_eq!(deal.env.balance(&deal.receiver_ata), DEAL_AMOUNT);
}

#[test]
fn cancel_after_release_is_rejected() {
    let mut deal = Deal::funded();
    deal.release().expect("release");
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::AccountNotInitialized),
        |d| d.cancel(),
    );
}

#[test]
fn release_after_cancel_is_rejected() {
    let mut deal = Deal::funded();
    deal.cancel().expect("cancel");
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::AccountNotInitialized),
        |d| d.release(),
    );
    assert_eq!(deal.env.balance(&deal.sender_ata), INITIAL_BALANCE);
}

#[test]
fn cancel_twice_is_rejected() {
    let mut deal = Deal::funded();
    deal.cancel().expect("cancel");
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::AccountNotInitialized),
        |d| d.cancel(),
    );
}

#[test]
fn deposit_after_cancel_is_rejected() {
    let mut deal = Deal::created();
    deal.cancel().expect("cancel");
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::AccountNotInitialized),
        |d| d.deposit(),
    );
}

// --- mint substitution -----------------------------------------------------

/// Second mint plus a funded sender account for it.
fn other_mint(deal: &mut Deal) -> (anchor_lang::prelude::Pubkey, anchor_lang::prelude::Pubkey) {
    let token_program = deal.token_program;
    let mint = deal
        .env
        .create_mint(&deal.mint_authority.pubkey(), &token_program);
    let sender_ata = deal
        .env
        .create_ata(&deal.sender.pubkey(), &mint, &token_program);
    deal.env.mint_to(
        &deal.mint_authority,
        &mint,
        &sender_ata,
        &token_program,
        INITIAL_BALANCE,
    );
    (mint, sender_ata)
}

#[test]
fn deposit_with_other_mint_is_rejected() {
    let mut deal = Deal::created();
    let (mint, sender_ata) = other_mint(&mut deal);
    let mut accounts = deal.accounts();
    accounts.mint = mint;
    accounts.sender_token_account = sender_ata;
    let ix = deposit_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintHasOne), |d| {
        d.env.send(ix, &[&sender])
    });
    assert_eq!(deal.env.balance(&sender_ata), INITIAL_BALANCE);
}

#[test]
fn deposit_from_token_account_of_other_mint_is_rejected() {
    let mut deal = Deal::created();
    let (_, sender_other_ata) = other_mint(&mut deal);
    let mut accounts = deal.accounts();
    accounts.sender_token_account = sender_other_ata;
    let ix = deposit_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::ConstraintTokenMint),
        |d| d.env.send(ix, &[&sender]),
    );
}

#[test]
fn release_with_other_mint_is_rejected() {
    let mut deal = Deal::funded();
    let (mint, _) = other_mint(&mut deal);
    let token_program = deal.token_program;
    let receiver_other_ata = deal
        .env
        .create_ata(&deal.receiver.pubkey(), &mint, &token_program);
    let mut accounts = deal.accounts();
    accounts.mint = mint;
    accounts.receiver_token_account = receiver_other_ata;
    let ix = release_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintHasOne), |d| {
        d.env.send(ix, &[&sender])
    });
}

#[test]
fn initialize_with_permanent_delegate_mint_is_rejected() {
    let mut deal = Deal::new();
    let delegate = Keypair::new();
    let mint = deal
        .env
        .create_permanent_delegate_mint(&deal.mint_authority.pubkey(), &delegate.pubkey());
    let mut accounts = deal.init_accounts();
    accounts.mint = mint;
    let ix = initialize_ix(&accounts, DEAL_ID, DEAL_AMOUNT);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, ERR_UNSUPPORTED_MINT_EXTENSION, |d| {
        d.env.send(ix, &[&sender])
    });
}

// --- receiver substitution -------------------------------------------------

#[test]
fn release_to_other_receiver_is_rejected() {
    let mut deal = Deal::funded();
    let attacker = deal.env.wallet();
    let token_program = deal.token_program;
    let attacker_ata = deal
        .env
        .create_ata(&attacker.pubkey(), &deal.mint, &token_program);
    let mut accounts = deal.accounts();
    accounts.receiver = attacker.pubkey();
    accounts.receiver_token_account = attacker_ata;
    let ix = release_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintHasOne), |d| {
        d.env.send(ix, &[&sender])
    });
    assert_eq!(deal.env.balance(&attacker_ata), 0);
}

#[test]
fn release_to_token_account_not_owned_by_receiver_is_rejected() {
    let mut deal = Deal::funded();
    let attacker = deal.env.wallet();
    let token_program = deal.token_program;
    let attacker_ata = deal
        .env
        .create_ata(&attacker.pubkey(), &deal.mint, &token_program);
    let mut accounts = deal.accounts();
    accounts.receiver_token_account = attacker_ata;
    let ix = release_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(
        &mut deal,
        // `associated_token::authority` is checked first: owner != receiver.
        anchor_code(ErrorCode::ConstraintTokenOwner),
        |d| d.env.send(ix, &[&sender]),
    );
    assert_eq!(deal.env.balance(&attacker_ata), 0);
}

#[test]
fn release_with_vault_of_another_deal_is_rejected() {
    let mut deal = Deal::funded();
    // Second funded deal of the same sender.
    let second_id = DEAL_ID + 1;
    let (second_escrow, _) = escrow_pda(&deal.sender.pubkey(), second_id);
    let (second_vault, _) = vault_pda(&second_escrow);
    let mut init = deal.init_accounts();
    init.escrow = second_escrow;
    init.vault = second_vault;
    let sender = deal.sender.insecure_clone();
    deal.env
        .send(initialize_ix(&init, second_id, DEAL_AMOUNT), &[&sender])
        .expect("second deal");
    let mut second = deal.accounts();
    second.escrow = second_escrow;
    second.vault = second_vault;
    deal.env
        .send(deposit_ix(&second), &[&sender])
        .expect("second deposit");

    // Release deal 1 but point at deal 2's vault.
    let mut accounts = deal.accounts();
    accounts.vault = second_vault;
    let ix = release_ix(&accounts);
    let before_second = deal.env.snapshot(&[second_escrow, second_vault]);
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintSeeds), |d| {
        d.env.send(ix, &[&sender])
    });
    assert_eq!(
        deal.env.snapshot(&[second_escrow, second_vault]),
        before_second
    );
}

// --- wrong signer ----------------------------------------------------------

#[test]
fn receiver_cannot_release() {
    let mut deal = Deal::funded();
    // Receiver puts itself into the sender slot and signs.
    let mut accounts = deal.accounts();
    accounts.sender = deal.receiver.pubkey();
    let ix = release_ix(&accounts);
    let receiver = deal.receiver.insecure_clone();
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintSeeds), |d| {
        d.env.send(ix, &[&receiver])
    });
}

#[test]
fn stranger_cannot_cancel() {
    let mut deal = Deal::funded();
    let stranger = deal.env.wallet();
    let token_program = deal.token_program;
    let stranger_ata = deal
        .env
        .create_ata(&stranger.pubkey(), &deal.mint, &token_program);
    let mut accounts = deal.accounts();
    accounts.sender = stranger.pubkey();
    accounts.sender_token_account = stranger_ata;
    let ix = cancel_ix(&accounts);
    assert_rejected(&mut deal, anchor_code(ErrorCode::ConstraintSeeds), |d| {
        d.env.send(ix, &[&stranger])
    });
    assert_eq!(deal.env.balance(&stranger_ata), 0);
}

#[test]
fn release_without_sender_signature_is_rejected() {
    let mut deal = Deal::funded();
    let ix = unsign(release_ix(&deal.accounts()), &deal.sender.pubkey());
    assert_rejected(&mut deal, anchor_code(ErrorCode::AccountNotSigner), |d| {
        d.env.send(ix, &[])
    });
}

#[test]
fn cancel_without_sender_signature_is_rejected() {
    let mut deal = Deal::funded();
    let ix = unsign(cancel_ix(&deal.accounts()), &deal.sender.pubkey());
    assert_rejected(&mut deal, anchor_code(ErrorCode::AccountNotSigner), |d| {
        d.env.send(ix, &[])
    });
}

#[test]
fn initialize_without_sender_signature_is_rejected() {
    let mut deal = Deal::new();
    let ix = unsign(
        initialize_ix(&deal.init_accounts(), DEAL_ID, DEAL_AMOUNT),
        &deal.sender.pubkey(),
    );
    assert_rejected(&mut deal, anchor_code(ErrorCode::AccountNotSigner), |d| {
        d.env.send(ix, &[])
    });
}

#[test]
fn cancel_refund_to_foreign_token_account_is_rejected() {
    let mut deal = Deal::funded();
    // Sender signs, but tries to send the refund to the receiver's account.
    let mut accounts = deal.accounts();
    accounts.sender_token_account = deal.receiver_ata;
    let ix = cancel_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::ConstraintTokenOwner),
        |d| d.env.send(ix, &[&sender]),
    );
}

// --- insufficient balance --------------------------------------------------

#[test]
fn deposit_with_insufficient_balance_is_rejected() {
    let mut deal = Deal::new();
    deal.amount = INITIAL_BALANCE + 1;
    deal.initialize().expect("initialize");
    assert_rejected(&mut deal, ERR_INSUFFICIENT_BALANCE, |d| d.deposit());
}

// --- token program ---------------------------------------------------------

#[test]
fn deposit_with_wrong_token_program_is_rejected() {
    let mut deal = Deal::created();
    let mut accounts = deal.accounts();
    accounts.token_program = legacy_token();
    let ix = deposit_ix(&accounts);
    let sender = deal.sender.insecure_clone();
    assert_rejected(
        &mut deal,
        anchor_code(ErrorCode::ConstraintMintTokenProgram),
        |d| d.env.send(ix, &[&sender]),
    );
}

#[test]
fn initialize_with_non_token_program_is_rejected() {
    let mut deal = Deal::new();
    let mut accounts = deal.init_accounts();
    accounts.token_program = anchor_lang::system_program::ID;
    let ix = initialize_ix(&accounts, DEAL_ID, DEAL_AMOUNT);
    let sender = deal.sender.insecure_clone();
    assert_rejected(&mut deal, anchor_code(ErrorCode::InvalidProgramId), |d| {
        d.env.send(ix, &[&sender])
    });
}
