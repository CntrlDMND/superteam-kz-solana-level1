//! `create_token_account`: creates the associated token account with the
//! right owner, mint and token program.

mod common;

use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn creates_associated_token_account() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let owner = Keypair::new();

    let ix = create_token_account_ix(&env.payer.pubkey(), &owner.pubkey(), &mint);
    env.send(ix, &[])
        .expect("create_token_account must succeed");

    let address = ata(&owner.pubkey(), &mint);
    // The account lives at the canonical ATA address and belongs to Token-2022.
    assert_eq!(env.account_owner(&address), token_program());

    let state = env.token_state(&address);
    assert_eq!(state.owner, owner.pubkey(), "token account owner");
    assert_eq!(state.mint, mint, "token account mint");
    assert_eq!(state.amount, 0, "a new token account is empty");
    assert!(
        Option::<anchor_lang::prelude::Pubkey>::from(state.delegate).is_none(),
        "a new token account has no delegate"
    );
    // Creating an account mints nothing.
    assert_eq!(env.supply(&mint), 0);
}

#[test]
fn owner_does_not_need_to_sign() {
    // The payer funds the account for someone else; only the payer signs.
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let owner = Keypair::new();

    let address = env.create_token_account(&owner.pubkey(), &mint);
    assert_eq!(env.token_state(&address).owner, owner.pubkey());
    assert_ne!(env.token_state(&address).owner, env.payer.pubkey());
}

#[test]
fn cannot_create_same_token_account_twice() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let owner = Keypair::new();
    env.create_token_account(&owner.pubkey(), &mint);

    let ix = create_token_account_ix(&env.payer.pubkey(), &owner.pubkey(), &mint);
    assert!(
        env.send(ix, &[]).is_err(),
        "`init` must reject an existing account"
    );
}
