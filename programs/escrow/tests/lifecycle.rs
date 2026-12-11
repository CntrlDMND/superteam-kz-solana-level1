//! Positive end-to-end flows: release, cancel, isolation of deals and the
//! legacy Token Program path.

mod common;

use common::*;
use escrow::state::EscrowStatus;
use solana_signer::Signer;

#[test]
fn release_end_to_end() {
    let mut deal = Deal::new();
    let sender_lamports_before = deal.env.lamports(&deal.sender.pubkey());
    let supply_before = deal.env.supply(&deal.mint);

    // initialize: state PDA + empty vault bound to the deal, mint and program.
    deal.initialize().expect("initialize must succeed");
    let state = deal.env.escrow_state(&deal.escrow);
    let (expected_escrow, bump) = escrow_pda(&deal.sender.pubkey(), DEAL_ID);
    let (expected_vault, vault_bump) = vault_pda(&deal.escrow);
    assert_eq!(deal.escrow, expected_escrow);
    assert_eq!(deal.vault, expected_vault);
    assert_eq!(state.sender, deal.sender.pubkey());
    assert_eq!(state.receiver, deal.receiver.pubkey());
    assert_eq!(state.mint, deal.mint);
    assert_eq!(state.amount, DEAL_AMOUNT);
    assert_eq!(state.deal_id, DEAL_ID);
    assert_eq!(state.bump, bump);
    assert_eq!(state.vault_bump, vault_bump);
    assert_eq!(state.status, EscrowStatus::Created);
    assert_eq!(deal.env.owner_program(&deal.escrow), escrow::ID);

    let vault = deal.env.token_state(&deal.vault);
    assert_eq!(vault.mint, deal.mint);
    assert_eq!(vault.owner, deal.escrow, "vault authority is the deal PDA");
    assert_eq!(vault.amount, 0);
    assert_eq!(deal.env.owner_program(&deal.vault), token_2022());

    // deposit: exact amount moves into the vault.
    deal.deposit().expect("deposit must succeed");
    assert_eq!(
        deal.env.escrow_state(&deal.escrow).status,
        EscrowStatus::Funded
    );
    assert_eq!(deal.env.balance(&deal.vault), DEAL_AMOUNT);
    assert_eq!(
        deal.env.balance(&deal.sender_ata),
        INITIAL_BALANCE - DEAL_AMOUNT
    );
    assert_eq!(deal.env.balance(&deal.receiver_ata), 0);

    // release: tokens to the receiver ATA, vault and state closed.
    deal.release().expect("release must succeed");
    assert_eq!(deal.env.balance(&deal.receiver_ata), DEAL_AMOUNT);
    assert_eq!(
        deal.env.balance(&deal.sender_ata),
        INITIAL_BALANCE - DEAL_AMOUNT
    );
    assert!(!deal.env.exists(&deal.vault), "vault must be closed");
    assert!(!deal.env.exists(&deal.escrow), "state must be closed");
    assert_eq!(deal.env.supply(&deal.mint), supply_before);
    assert_eq!(
        deal.env.lamports(&deal.sender.pubkey()),
        sender_lamports_before,
        "all rent returns to the sender"
    );
}

#[test]
fn cancel_end_to_end_after_deposit() {
    let mut deal = Deal::new();
    let sender_lamports_before = deal.env.lamports(&deal.sender.pubkey());

    deal.initialize().expect("initialize must succeed");
    deal.deposit().expect("deposit must succeed");
    assert_eq!(deal.env.balance(&deal.vault), DEAL_AMOUNT);

    deal.cancel().expect("cancel must succeed");
    assert_eq!(deal.env.balance(&deal.sender_ata), INITIAL_BALANCE);
    assert_eq!(deal.env.balance(&deal.receiver_ata), 0);
    assert!(!deal.env.exists(&deal.vault), "vault must be closed");
    assert!(!deal.env.exists(&deal.escrow), "state must be closed");
    assert_eq!(
        deal.env.lamports(&deal.sender.pubkey()),
        sender_lamports_before
    );
}

#[test]
fn cancel_before_deposit_closes_empty_deal() {
    let mut deal = Deal::created();
    deal.cancel().expect("cancel must succeed");
    assert_eq!(deal.env.balance(&deal.sender_ata), INITIAL_BALANCE);
    assert!(!deal.env.exists(&deal.vault));
    assert!(!deal.env.exists(&deal.escrow));
}

#[test]
fn deals_have_unique_state_and_vault() {
    let mut deal = Deal::funded();

    // Second deal of the same sender with another deal_id.
    let second_id = DEAL_ID + 1;
    let (second_escrow, _) = escrow_pda(&deal.sender.pubkey(), second_id);
    let (second_vault, _) = vault_pda(&second_escrow);
    assert_ne!(second_escrow, deal.escrow);
    assert_ne!(second_vault, deal.vault);
    let mut accounts = deal.init_accounts();
    accounts.escrow = second_escrow;
    accounts.vault = second_vault;
    let ix = initialize_ix(&accounts, second_id, 1_000);
    deal.env
        .send(ix, &[&deal.sender])
        .expect("second deal must be created");

    // Another sender may reuse the same deal_id: the PDA differs.
    let other_sender = deal.env.wallet();
    let (other_escrow, _) = escrow_pda(&other_sender.pubkey(), DEAL_ID);
    assert_ne!(other_escrow, deal.escrow);

    // Releasing the first deal leaves the second untouched.
    deal.release().expect("release must succeed");
    let second = deal.env.escrow_state(&second_escrow);
    assert_eq!(second.deal_id, second_id);
    assert_eq!(second.status, EscrowStatus::Created);
    assert_eq!(deal.env.balance(&second_vault), 0);
}

#[test]
fn tokens_sent_to_vault_cannot_block_release() {
    let mut deal = Deal::funded();
    // A third party pushes extra tokens into the vault.
    let stranger = deal.env.wallet();
    let stranger_ata = deal
        .env
        .create_ata(&stranger.pubkey(), &deal.mint, &deal.token_program);
    deal.env.mint_to(
        &deal.mint_authority,
        &deal.mint,
        &stranger_ata,
        &deal.token_program,
        7,
    );
    deal.env
        .token_transfer(
            &stranger,
            &deal.mint,
            &stranger_ata,
            &deal.vault,
            &deal.token_program,
            7,
        )
        .expect("plain transfer to the vault");

    deal.release().expect("release must still succeed");
    assert_eq!(deal.env.balance(&deal.receiver_ata), DEAL_AMOUNT + 7);
    assert!(!deal.env.exists(&deal.vault));
    assert!(!deal.env.exists(&deal.escrow));
}

#[test]
fn release_works_with_legacy_token_program() {
    let mut deal = Deal::with_token_program(legacy_token());
    deal.initialize().expect("initialize must succeed");
    assert_eq!(deal.env.owner_program(&deal.vault), legacy_token());
    deal.deposit().expect("deposit must succeed");
    deal.release().expect("release must succeed");
    assert_eq!(deal.env.balance(&deal.receiver_ata), DEAL_AMOUNT);
    assert!(!deal.env.exists(&deal.vault));
    assert!(!deal.env.exists(&deal.escrow));
}
