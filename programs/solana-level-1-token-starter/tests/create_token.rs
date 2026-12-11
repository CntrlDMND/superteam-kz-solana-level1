//! `create_token`: the mint is created by Token-2022 with the requested
//! decimals, authorities and zero supply.

mod common;

use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

#[test]
fn creates_token_2022_mint() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = Keypair::new();

    let ix = create_token_ix(
        &env.payer.pubkey(),
        &authority.pubkey(),
        &mint.pubkey(),
        DECIMALS,
    );
    env.send(ix, &[&authority, &mint])
        .expect("create_token must succeed");

    // The mint account is owned by the Token-2022 program.
    assert_eq!(env.account_owner(&mint.pubkey()), token_program());

    let state = env.mint_state(&mint.pubkey());
    assert!(state.is_initialized, "mint must be initialized");
    assert_eq!(state.decimals, DECIMALS);
    assert_eq!(state.supply, 0, "a new mint has zero supply");
    assert_eq!(
        Option::<_>::from(state.mint_authority),
        Some(authority.pubkey()),
        "mint authority must be the `authority` signer"
    );
    assert_eq!(
        Option::<_>::from(state.freeze_authority),
        Some(authority.pubkey()),
        "freeze authority must be the `authority` signer"
    );
}

#[test]
fn creates_mint_with_requested_decimals() {
    for decimals in [0u8, 9] {
        let mut env = TestEnv::new();
        let authority = Keypair::new();
        let mint = Keypair::new();
        let ix = create_token_ix(
            &env.payer.pubkey(),
            &authority.pubkey(),
            &mint.pubkey(),
            decimals,
        );
        env.send(ix, &[&authority, &mint])
            .expect("create_token must succeed");
        assert_eq!(env.mint_state(&mint.pubkey()).decimals, decimals);
    }
}

#[test]
fn cannot_create_same_mint_twice() {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = Keypair::new();
    let ix = create_token_ix(
        &env.payer.pubkey(),
        &authority.pubkey(),
        &mint.pubkey(),
        DECIMALS,
    );
    env.send(ix.clone(), &[&authority, &mint])
        .expect("first create_token must succeed");

    // `init` refuses an account that already exists.
    let second = env.send(ix, &[&authority, &mint]);
    assert!(
        second.is_err(),
        "re-initializing an existing mint must fail"
    );
    assert_eq!(env.mint_state(&mint.pubkey()).decimals, DECIMALS);
}
