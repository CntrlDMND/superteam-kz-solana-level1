//! Shared LiteSVM fixture for the escrow tests.
//!
//! Every test starts from a fresh `LiteSVM` with the compiled escrow program
//! from `target/deploy`. Mints and token accounts are created with the real
//! Token-2022 / Token / Associated Token programs bundled with LiteSVM.
//! Keypairs live only in memory.

#![allow(dead_code)]

use anchor_lang::{prelude::Pubkey, AccountDeserialize, InstructionData, ToAccountMetas};
use anchor_spl::{
    associated_token::{
        get_associated_token_address_with_program_id, spl_associated_token_account,
    },
    token_2022::spl_token_2022::{self, extension::ExtensionType},
    token_interface::{Mint, TokenAccount},
};
use escrow::state::{EscrowState, ESCROW_SEED, VAULT_SEED};
use litesvm::{types::FailedTransactionMetadata, LiteSVM};
use solana_keypair::Keypair;
use solana_message::{AccountMeta, Instruction, Message};
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::{fs, path::PathBuf};

pub const DECIMALS: u8 = 6;
pub const SOL: u64 = 1_000_000_000;
pub const INITIAL_BALANCE: u64 = 1_000_000;
pub const DEAL_AMOUNT: u64 = 400_000;
pub const DEAL_ID: u64 = 42;

/// Custom escrow errors (`#[error_code]` numbering starts at 6000).
pub const ERR_AMOUNT_MUST_BE_POSITIVE: u32 = 6000;
pub const ERR_RECEIVER_IS_SENDER: u32 = 6001;
pub const ERR_DEAL_NOT_CREATED: u32 = 6002;
pub const ERR_DEAL_NOT_FUNDED: u32 = 6003;
pub const ERR_DEAL_ALREADY_FINISHED: u32 = 6004;
pub const ERR_INSUFFICIENT_BALANCE: u32 = 6005;
pub const ERR_DEPOSIT_AMOUNT_MISMATCH: u32 = 6006;
pub const ERR_UNSUPPORTED_MINT_EXTENSION: u32 = 6007;

pub type TxResult = Result<(), FailedTransactionMetadata>;

pub fn token_2022() -> Pubkey {
    anchor_spl::token_2022::ID
}

pub fn legacy_token() -> Pubkey {
    anchor_spl::token::ID
}

fn program_bytes() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/deploy/escrow.so");
    fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "Build the program with `anchor build --ignore-keys` before running tests. Could not read {}: {error}",
            path.display()
        )
    })
}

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
// Addresses
// ---------------------------------------------------------------------------

pub fn escrow_pda(sender: &Pubkey, deal_id: u64) -> (Pubkey, u8) {
    Pubkey::find_program_address(
        &[ESCROW_SEED, sender.as_ref(), &deal_id.to_le_bytes()],
        &escrow::ID,
    )
}

pub fn vault_pda(escrow: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[VAULT_SEED, escrow.as_ref()], &escrow::ID)
}

pub fn ata(owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Pubkey {
    get_associated_token_address_with_program_id(owner, mint, token_program)
}

// ---------------------------------------------------------------------------
// Escrow instruction builders
// ---------------------------------------------------------------------------

pub struct InitializeAccounts {
    pub sender: Pubkey,
    pub receiver: Pubkey,
    pub mint: Pubkey,
    pub escrow: Pubkey,
    pub vault: Pubkey,
    pub token_program: Pubkey,
}

pub fn initialize_ix(a: &InitializeAccounts, deal_id: u64, amount: u64) -> Instruction {
    Instruction {
        program_id: escrow::ID,
        accounts: to_metas(escrow::accounts::Initialize {
            sender: a.sender,
            receiver: a.receiver,
            mint: a.mint,
            escrow: a.escrow,
            vault: a.vault,
            token_program: a.token_program,
            system_program: anchor_lang::system_program::ID,
        }),
        data: escrow::instruction::Initialize { deal_id, amount }.data(),
    }
}

pub struct DealAccounts {
    pub sender: Pubkey,
    pub receiver: Pubkey,
    pub mint: Pubkey,
    pub escrow: Pubkey,
    pub vault: Pubkey,
    pub sender_token_account: Pubkey,
    pub receiver_token_account: Pubkey,
    pub token_program: Pubkey,
}

pub fn deposit_ix(a: &DealAccounts) -> Instruction {
    Instruction {
        program_id: escrow::ID,
        accounts: to_metas(escrow::accounts::Deposit {
            sender: a.sender,
            escrow: a.escrow,
            mint: a.mint,
            sender_token_account: a.sender_token_account,
            vault: a.vault,
            token_program: a.token_program,
        }),
        data: escrow::instruction::Deposit {}.data(),
    }
}

pub fn release_ix(a: &DealAccounts) -> Instruction {
    Instruction {
        program_id: escrow::ID,
        accounts: to_metas(escrow::accounts::Release {
            sender: a.sender,
            receiver: a.receiver,
            mint: a.mint,
            escrow: a.escrow,
            vault: a.vault,
            receiver_token_account: a.receiver_token_account,
            token_program: a.token_program,
        }),
        data: escrow::instruction::Release {}.data(),
    }
}

pub fn cancel_ix(a: &DealAccounts) -> Instruction {
    Instruction {
        program_id: escrow::ID,
        accounts: to_metas(escrow::accounts::Cancel {
            sender: a.sender,
            mint: a.mint,
            escrow: a.escrow,
            vault: a.vault,
            sender_token_account: a.sender_token_account,
            token_program: a.token_program,
        }),
        data: escrow::instruction::Cancel {}.data(),
    }
}

/// Clears the signer flag of `key` so the instruction can be sent unsigned.
pub fn unsign(mut ix: Instruction, key: &Pubkey) -> Instruction {
    for meta in ix.accounts.iter_mut() {
        if meta.pubkey == *key {
            meta.is_signer = false;
        }
    }
    ix
}

// ---------------------------------------------------------------------------
// Test environment
// ---------------------------------------------------------------------------

pub struct TestEnv {
    pub svm: LiteSVM,
    /// Pays transaction fees only, so balances of the parties change only by
    /// rent and tokens.
    pub fee_payer: Keypair,
}

impl TestEnv {
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(escrow::ID, &program_bytes())
            .expect("escrow program must load");
        let fee_payer = Keypair::new();
        svm.airdrop(&fee_payer.pubkey(), 100 * SOL)
            .expect("airdrop must succeed");
        Self { svm, fee_payer }
    }

    pub fn wallet(&mut self) -> Keypair {
        let wallet = Keypair::new();
        self.svm
            .airdrop(&wallet.pubkey(), 10 * SOL)
            .expect("airdrop must succeed");
        wallet
    }

    pub fn send_many(&mut self, instructions: &[Instruction], signers: &[&Keypair]) -> TxResult {
        let mut all: Vec<&Keypair> = vec![&self.fee_payer];
        for signer in signers {
            if !all.iter().any(|s| s.pubkey() == signer.pubkey()) {
                all.push(signer);
            }
        }
        let message = Message::new(instructions, Some(&self.fee_payer.pubkey()));
        let transaction = Transaction::new(&all, message, self.svm.latest_blockhash());
        let result = self.svm.send_transaction(transaction).map(|_| ());
        self.svm.expire_blockhash();
        result
    }

    pub fn send(&mut self, instruction: Instruction, signers: &[&Keypair]) -> TxResult {
        self.send_many(&[instruction], signers)
    }

    /// Creates a mint under `token_program` with the given Token-2022
    /// extensions initialized by `extension_ixs` before `InitializeMint2`.
    fn create_mint_with(
        &mut self,
        authority: &Pubkey,
        token_program: &Pubkey,
        extensions: &[ExtensionType],
        extension_ixs: impl FnOnce(&Pubkey) -> Vec<Instruction>,
    ) -> Pubkey {
        let mint = Keypair::new();
        let space =
            ExtensionType::try_calculate_account_len::<spl_token_2022::state::Mint>(extensions)
                .expect("mint size");
        let lamports = self.svm.minimum_balance_for_rent_exemption(space);
        let mut ixs = vec![create_account_ix(
            &self.fee_payer.pubkey(),
            &mint.pubkey(),
            lamports,
            space as u64,
            token_program,
        )];
        ixs.extend(extension_ixs(&mint.pubkey()));
        ixs.push(
            spl_token_2022::instruction::initialize_mint2(
                token_program,
                &mint.pubkey(),
                authority,
                Some(authority),
                DECIMALS,
            )
            .expect("initialize_mint2"),
        );
        self.send_many(&ixs, &[&mint])
            .expect("mint must be created");
        mint.pubkey()
    }

    pub fn create_mint(&mut self, authority: &Pubkey, token_program: &Pubkey) -> Pubkey {
        self.create_mint_with(authority, token_program, &[], |_| vec![])
    }

    /// Token-2022 mint with the PermanentDelegate extension: the delegate can
    /// move tokens out of any account of this mint, including a vault.
    pub fn create_permanent_delegate_mint(
        &mut self,
        authority: &Pubkey,
        delegate: &Pubkey,
    ) -> Pubkey {
        let program = token_2022();
        let delegate = *delegate;
        self.create_mint_with(
            authority,
            &program,
            &[ExtensionType::PermanentDelegate],
            move |mint| {
                vec![spl_token_2022::instruction::initialize_permanent_delegate(
                    &program, mint, &delegate,
                )
                .expect("initialize_permanent_delegate")]
            },
        )
    }

    pub fn create_ata(&mut self, owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Pubkey {
        let ix = spl_associated_token_account::instruction::create_associated_token_account(
            &self.fee_payer.pubkey(),
            owner,
            mint,
            token_program,
        );
        self.send(ix, &[]).expect("ATA must be created");
        ata(owner, mint, token_program)
    }

    pub fn mint_to(
        &mut self,
        authority: &Keypair,
        mint: &Pubkey,
        account: &Pubkey,
        token_program: &Pubkey,
        amount: u64,
    ) {
        let ix = spl_token_2022::instruction::mint_to(
            token_program,
            mint,
            account,
            &authority.pubkey(),
            &[],
            amount,
        )
        .expect("mint_to");
        self.send(ix, &[authority]).expect("mint_to must succeed");
    }

    /// Plain Token-2022 `transfer_checked` outside the escrow program.
    pub fn token_transfer(
        &mut self,
        owner: &Keypair,
        mint: &Pubkey,
        from: &Pubkey,
        to: &Pubkey,
        token_program: &Pubkey,
        amount: u64,
    ) -> TxResult {
        let ix = spl_token_2022::instruction::transfer_checked(
            token_program,
            from,
            mint,
            to,
            &owner.pubkey(),
            &[],
            amount,
            DECIMALS,
        )
        .expect("transfer_checked");
        self.send(ix, &[owner])
    }

    // -- state readers ------------------------------------------------------

    pub fn exists(&self, address: &Pubkey) -> bool {
        self.svm
            .get_account(address)
            .map(|account| account.lamports > 0)
            .unwrap_or(false)
    }

    pub fn lamports(&self, address: &Pubkey) -> u64 {
        self.svm
            .get_account(address)
            .map(|account| account.lamports)
            .unwrap_or(0)
    }

    pub fn owner_program(&self, address: &Pubkey) -> Pubkey {
        self.svm
            .get_account(address)
            .expect("account must exist")
            .owner
    }

    pub fn escrow_state(&self, address: &Pubkey) -> EscrowState {
        let account = self.svm.get_account(address).expect("escrow must exist");
        EscrowState::try_deserialize(&mut account.data.as_slice()).expect("escrow must deserialize")
    }

    pub fn token_state(&self, address: &Pubkey) -> TokenAccount {
        let account = self
            .svm
            .get_account(address)
            .expect("token account must exist");
        TokenAccount::try_deserialize(&mut account.data.as_slice())
            .expect("token account must deserialize")
    }

    pub fn mint_state(&self, address: &Pubkey) -> Mint {
        let account = self.svm.get_account(address).expect("mint must exist");
        Mint::try_deserialize(&mut account.data.as_slice()).expect("mint must deserialize")
    }

    pub fn balance(&self, address: &Pubkey) -> u64 {
        self.token_state(address).amount
    }

    pub fn supply(&self, mint: &Pubkey) -> u64 {
        self.mint_state(mint).supply
    }

    /// Copies (lamports, owner, data) of the given accounts; `None` when an
    /// account does not exist.
    pub fn snapshot(&self, addresses: &[Pubkey]) -> Vec<Option<(u64, Pubkey, Vec<u8>)>> {
        addresses
            .iter()
            .map(|address| {
                self.svm
                    .get_account(address)
                    .filter(|account| account.lamports > 0)
                    .map(|account| (account.lamports, account.owner, account.data))
            })
            .collect()
    }
}

fn create_account_ix(
    payer: &Pubkey,
    new_account: &Pubkey,
    lamports: u64,
    space: u64,
    owner: &Pubkey,
) -> Instruction {
    // System program `CreateAccount` (instruction index 0).
    let mut data = Vec::with_capacity(52);
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&lamports.to_le_bytes());
    data.extend_from_slice(&space.to_le_bytes());
    data.extend_from_slice(owner.as_ref());
    Instruction {
        program_id: anchor_lang::system_program::ID,
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new(*new_account, true),
        ],
        data,
    }
}

// ---------------------------------------------------------------------------
// Deal fixture
// ---------------------------------------------------------------------------

/// A mint, a funded sender, a receiver with an ATA and the addresses of one
/// deal. `initialize`/`deposit` are not executed yet.
pub struct Deal {
    pub env: TestEnv,
    pub mint_authority: Keypair,
    pub sender: Keypair,
    pub receiver: Keypair,
    pub mint: Pubkey,
    pub token_program: Pubkey,
    pub sender_ata: Pubkey,
    pub receiver_ata: Pubkey,
    pub deal_id: u64,
    pub amount: u64,
    pub escrow: Pubkey,
    pub vault: Pubkey,
}

impl Deal {
    pub fn new() -> Self {
        Self::with_token_program(token_2022())
    }

    pub fn with_token_program(token_program: Pubkey) -> Self {
        let mut env = TestEnv::new();
        let mint_authority = Keypair::new();
        let sender = env.wallet();
        let receiver = env.wallet();
        let mint = env.create_mint(&mint_authority.pubkey(), &token_program);
        let sender_ata = env.create_ata(&sender.pubkey(), &mint, &token_program);
        let receiver_ata = env.create_ata(&receiver.pubkey(), &mint, &token_program);
        env.mint_to(
            &mint_authority,
            &mint,
            &sender_ata,
            &token_program,
            INITIAL_BALANCE,
        );
        let (escrow, _) = escrow_pda(&sender.pubkey(), DEAL_ID);
        let (vault, _) = vault_pda(&escrow);
        Self {
            env,
            mint_authority,
            sender,
            receiver,
            mint,
            token_program,
            sender_ata,
            receiver_ata,
            deal_id: DEAL_ID,
            amount: DEAL_AMOUNT,
            escrow,
            vault,
        }
    }

    pub fn init_accounts(&self) -> InitializeAccounts {
        InitializeAccounts {
            sender: self.sender.pubkey(),
            receiver: self.receiver.pubkey(),
            mint: self.mint,
            escrow: self.escrow,
            vault: self.vault,
            token_program: self.token_program,
        }
    }

    pub fn accounts(&self) -> DealAccounts {
        DealAccounts {
            sender: self.sender.pubkey(),
            receiver: self.receiver.pubkey(),
            mint: self.mint,
            escrow: self.escrow,
            vault: self.vault,
            sender_token_account: self.sender_ata,
            receiver_token_account: self.receiver_ata,
            token_program: self.token_program,
        }
    }

    pub fn initialize(&mut self) -> TxResult {
        let ix = initialize_ix(&self.init_accounts(), self.deal_id, self.amount);
        self.env.send(ix, &[&self.sender])
    }

    pub fn deposit(&mut self) -> TxResult {
        let ix = deposit_ix(&self.accounts());
        self.env.send(ix, &[&self.sender])
    }

    pub fn release(&mut self) -> TxResult {
        let ix = release_ix(&self.accounts());
        self.env.send(ix, &[&self.sender])
    }

    pub fn cancel(&mut self) -> TxResult {
        let ix = cancel_ix(&self.accounts());
        self.env.send(ix, &[&self.sender])
    }

    /// Deal in `Created` status.
    pub fn created() -> Self {
        let mut deal = Self::new();
        deal.initialize().expect("initialize must succeed");
        deal
    }

    /// Deal in `Funded` status.
    pub fn funded() -> Self {
        let mut deal = Self::created();
        deal.deposit().expect("deposit must succeed");
        deal
    }

    /// Every account a failed instruction could touch.
    pub fn watched(&self) -> Vec<Pubkey> {
        vec![
            self.escrow,
            self.vault,
            self.sender.pubkey(),
            self.receiver.pubkey(),
            self.sender_ata,
            self.receiver_ata,
            self.mint,
        ]
    }

    pub fn snapshot(&self) -> Vec<Option<(u64, Pubkey, Vec<u8>)>> {
        self.env.snapshot(&self.watched())
    }
}

// ---------------------------------------------------------------------------
// Error assertions
// ---------------------------------------------------------------------------

/// Asserts that instruction 0 failed with the given Anchor error number and
/// that the program logged it.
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

/// Asserts that `init` failed because the account already exists
/// (System Program `AccountAlreadyInUse`, custom error 0).
pub fn assert_account_already_in_use(result: TxResult) {
    let failure = result.expect_err("transaction must fail");
    assert_eq!(
        format!("{:?}", failure.err),
        "InstructionError(0, Custom(0))",
        "logs:\n{}",
        failure.meta.logs.join("\n")
    );
    assert!(
        failure
            .meta
            .logs
            .iter()
            .any(|line| line.contains("already in use")),
        "logs must mention `already in use`:\n{}",
        failure.meta.logs.join("\n")
    );
}

pub fn anchor_code(code: anchor_lang::error::ErrorCode) -> u32 {
    code.into()
}
