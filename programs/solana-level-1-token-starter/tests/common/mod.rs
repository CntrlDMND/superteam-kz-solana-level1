//! Shared LiteSVM fixture for the integration tests.
//!
//! Every test starts from a fresh `LiteSVM` instance with the compiled program
//! loaded from `target/deploy`, so tests are independent and deterministic.
//! Keypairs are generated in memory with `Keypair::new()`; nothing is read from
//! or written to disk.

#![allow(dead_code)]

use anchor_lang::{prelude::Pubkey, AccountDeserialize, InstructionData, ToAccountMetas};
use anchor_spl::token_interface::{Mint, TokenAccount};
use litesvm::{types::FailedTransactionMetadata, LiteSVM};
use solana_keypair::Keypair;
use solana_message::{AccountMeta, Instruction, Message};
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::{fs, path::PathBuf};

use solana_level_1_token_starter as program;

pub const DECIMALS: u8 = 6;
pub const AIRDROP_LAMPORTS: u64 = 10_000_000_000;

/// Custom program errors (`#[error_code]` numbering starts at 6000).
pub const ERR_AMOUNT_MUST_BE_POSITIVE: u32 = 6000;
pub const ERR_SOURCE_EQUALS_DESTINATION: u32 = 6001;
pub const ERR_INSUFFICIENT_BALANCE: u32 = 6002;

pub type TxResult = Result<(), FailedTransactionMetadata>;

/// Token program used for every new token in these tests (Token-2022).
pub fn token_program() -> Pubkey {
    anchor_spl::token_2022::ID
}

fn program_bytes() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/deploy/solana_level_1_token_starter.so");
    fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "Build the program with `anchor build --ignore-keys` before running tests. Could not read {}: {error}",
            path.display()
        )
    })
}

/// Converts Anchor-generated account metas into `solana_message::AccountMeta`.
fn to_metas(accounts: impl ToAccountMetas) -> Vec<AccountMeta> {
    accounts
        .to_account_metas(None)
        .into_iter()
        .map(|meta| AccountMeta {
            pubkey: meta.pubkey,
            is_signer: meta.is_signer,
            is_writable: meta.is_writable,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Instruction builders
// ---------------------------------------------------------------------------

pub fn create_token_ix(
    payer: &Pubkey,
    authority: &Pubkey,
    mint: &Pubkey,
    decimals: u8,
) -> Instruction {
    create_token_ix_with_program(payer, authority, mint, decimals, &token_program())
}

pub fn create_token_ix_with_program(
    payer: &Pubkey,
    authority: &Pubkey,
    mint: &Pubkey,
    decimals: u8,
    token_program: &Pubkey,
) -> Instruction {
    Instruction {
        program_id: program::ID,
        accounts: to_metas(program::accounts::CreateToken {
            payer: *payer,
            authority: *authority,
            mint: *mint,
            token_program: *token_program,
            system_program: anchor_lang::system_program::ID,
        }),
        data: program::instruction::CreateToken { decimals }.data(),
    }
}

pub fn create_token_account_ix(payer: &Pubkey, owner: &Pubkey, mint: &Pubkey) -> Instruction {
    Instruction {
        program_id: program::ID,
        accounts: to_metas(program::accounts::CreateTokenAccount {
            payer: *payer,
            owner: *owner,
            mint: *mint,
            token_account: ata(owner, mint),
            token_program: token_program(),
            associated_token_program: anchor_spl::associated_token::ID,
            system_program: anchor_lang::system_program::ID,
        }),
        data: program::instruction::CreateTokenAccount {}.data(),
    }
}

pub fn mint_tokens_ix(
    authority: &Pubkey,
    mint: &Pubkey,
    destination: &Pubkey,
    amount: u64,
) -> Instruction {
    Instruction {
        program_id: program::ID,
        accounts: to_metas(program::accounts::MintTokens {
            authority: *authority,
            mint: *mint,
            destination: *destination,
            token_program: token_program(),
        }),
        data: program::instruction::MintTokens { amount }.data(),
    }
}

pub fn transfer_tokens_ix(
    authority: &Pubkey,
    mint: &Pubkey,
    source: &Pubkey,
    destination: &Pubkey,
    amount: u64,
) -> Instruction {
    Instruction {
        program_id: program::ID,
        accounts: to_metas(program::accounts::TransferTokens {
            authority: *authority,
            mint: *mint,
            source: *source,
            destination: *destination,
            token_program: token_program(),
        }),
        data: program::instruction::TransferTokens { amount }.data(),
    }
}

pub fn burn_tokens_ix(
    authority: &Pubkey,
    mint: &Pubkey,
    source: &Pubkey,
    amount: u64,
) -> Instruction {
    burn_tokens_ix_with_program(authority, mint, source, amount, &token_program())
}

pub fn burn_tokens_ix_with_program(
    authority: &Pubkey,
    mint: &Pubkey,
    source: &Pubkey,
    amount: u64,
    token_program: &Pubkey,
) -> Instruction {
    Instruction {
        program_id: program::ID,
        accounts: to_metas(program::accounts::BurnTokens {
            authority: *authority,
            mint: *mint,
            source: *source,
            token_program: *token_program,
        }),
        data: program::instruction::BurnTokens { amount }.data(),
    }
}

/// Associated token account address for `owner` and `mint` under Token-2022.
pub fn ata(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    anchor_spl::associated_token::get_associated_token_address_with_program_id(
        owner,
        mint,
        &token_program(),
    )
}

// ---------------------------------------------------------------------------
// Test environment
// ---------------------------------------------------------------------------

pub struct TestEnv {
    pub svm: LiteSVM,
    pub payer: Keypair,
}

impl TestEnv {
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(program::ID, &program_bytes())
            .expect("program must load");
        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), AIRDROP_LAMPORTS)
            .expect("airdrop must succeed");
        Self { svm, payer }
    }

    /// Sends one instruction paid by `self.payer`, signed by the payer plus
    /// `extra_signers`. The blockhash is expired afterwards so that an
    /// identical follow-up transaction is not rejected as a duplicate.
    pub fn send(&mut self, instruction: Instruction, extra_signers: &[&Keypair]) -> TxResult {
        let mut signers: Vec<&Keypair> = vec![&self.payer];
        for signer in extra_signers {
            if !signers.iter().any(|s| s.pubkey() == signer.pubkey()) {
                signers.push(signer);
            }
        }
        let message = Message::new(&[instruction], Some(&self.payer.pubkey()));
        let transaction = Transaction::new(&signers, message, self.svm.latest_blockhash());
        let result = self.svm.send_transaction(transaction).map(|_| ());
        self.svm.expire_blockhash();
        result
    }

    /// Creates a Token-2022 mint with `DECIMALS`, owned by `authority`.
    pub fn create_mint(&mut self, authority: &Keypair) -> Pubkey {
        let mint = Keypair::new();
        let ix = create_token_ix(
            &self.payer.pubkey(),
            &authority.pubkey(),
            &mint.pubkey(),
            DECIMALS,
        );
        self.send(ix, &[authority, &mint])
            .expect("create_token must succeed");
        mint.pubkey()
    }

    /// Creates the associated token account of `owner` for `mint`.
    pub fn create_token_account(&mut self, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
        let ix = create_token_account_ix(&self.payer.pubkey(), owner, mint);
        self.send(ix, &[])
            .expect("create_token_account must succeed");
        ata(owner, mint)
    }

    pub fn mint_tokens(
        &mut self,
        authority: &Keypair,
        mint: &Pubkey,
        destination: &Pubkey,
        amount: u64,
    ) -> TxResult {
        let ix = mint_tokens_ix(&authority.pubkey(), mint, destination, amount);
        self.send(ix, &[authority])
    }

    pub fn transfer_tokens(
        &mut self,
        authority: &Keypair,
        mint: &Pubkey,
        source: &Pubkey,
        destination: &Pubkey,
        amount: u64,
    ) -> TxResult {
        let ix = transfer_tokens_ix(&authority.pubkey(), mint, source, destination, amount);
        self.send(ix, &[authority])
    }

    pub fn burn_tokens(
        &mut self,
        authority: &Keypair,
        mint: &Pubkey,
        source: &Pubkey,
        amount: u64,
    ) -> TxResult {
        let ix = burn_tokens_ix(&authority.pubkey(), mint, source, amount);
        self.send(ix, &[authority])
    }

    // -- state readers ------------------------------------------------------

    pub fn mint_state(&self, mint: &Pubkey) -> Mint {
        let account = self.svm.get_account(mint).expect("mint account must exist");
        Mint::try_deserialize(&mut account.data.as_slice()).expect("mint must deserialize")
    }

    pub fn token_state(&self, token_account: &Pubkey) -> TokenAccount {
        let account = self
            .svm
            .get_account(token_account)
            .expect("token account must exist");
        TokenAccount::try_deserialize(&mut account.data.as_slice())
            .expect("token account must deserialize")
    }

    pub fn account_owner(&self, address: &Pubkey) -> Pubkey {
        self.svm
            .get_account(address)
            .expect("account must exist")
            .owner
    }

    pub fn supply(&self, mint: &Pubkey) -> u64 {
        self.mint_state(mint).supply
    }

    pub fn balance(&self, token_account: &Pubkey) -> u64 {
        self.token_state(token_account).amount
    }
}

/// Fixture: a mint plus two funded owners with token accounts.
pub struct Funded {
    pub env: TestEnv,
    pub authority: Keypair,
    pub mint: Pubkey,
    pub alice: Keypair,
    pub alice_ata: Pubkey,
    pub bob: Keypair,
    pub bob_ata: Pubkey,
}

/// Mint with `initial` tokens already minted to Alice; Bob has an empty account.
pub fn funded(initial: u64) -> Funded {
    let mut env = TestEnv::new();
    let authority = Keypair::new();
    let mint = env.create_mint(&authority);
    let alice = Keypair::new();
    let bob = Keypair::new();
    let alice_ata = env.create_token_account(&alice.pubkey(), &mint);
    let bob_ata = env.create_token_account(&bob.pubkey(), &mint);
    env.mint_tokens(&authority, &mint, &alice_ata, initial)
        .expect("initial mint must succeed");
    Funded {
        env,
        authority,
        mint,
        alice,
        alice_ata,
        bob,
        bob_ata,
    }
}

// ---------------------------------------------------------------------------
// Error assertions
// ---------------------------------------------------------------------------

/// Asserts that the transaction failed in instruction 0 with the given Anchor
/// error number (custom program error or Anchor framework `ErrorCode`).
pub fn assert_anchor_error(result: TxResult, expected_code: u32) {
    let failure = result.expect_err("transaction must fail");
    let expected_err = format!("InstructionError(0, Custom({expected_code}))");
    assert_eq!(
        format!("{:?}", failure.err),
        expected_err,
        "unexpected error; program logs:\n{}",
        failure.meta.logs.join("\n")
    );
    let expected_log = format!("Error Number: {expected_code}.");
    assert!(
        failure
            .meta
            .logs
            .iter()
            .any(|line| line.contains(&expected_log)),
        "program logs must contain `{expected_log}`; logs:\n{}",
        failure.meta.logs.join("\n")
    );
}

/// Anchor framework error number for a constraint violation.
pub fn anchor_code(code: anchor_lang::error::ErrorCode) -> u32 {
    code.into()
}
