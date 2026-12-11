//! Minimal Token-2022 escrow: the sender locks tokens in a per-deal vault
//! until the deal is released to the receiver or cancelled.

use anchor_lang::prelude::*;

pub mod error;
pub mod instructions;
pub mod state;

pub use instructions::*;

declare_id!("CVQ9SrCpXL3G9YcddaaeswvH1fveScLur4LijjJvvtSB");

#[program]
pub mod escrow {
    use super::*;

    /// Creates the deal state PDA and its empty vault. Status: `Created`.
    pub fn initialize(ctx: Context<Initialize>, deal_id: u64, amount: u64) -> Result<()> {
        instructions::initialize::handler(ctx, deal_id, amount)
    }

    /// Moves exactly `amount` tokens from the sender into the vault.
    /// `Created` -> `Funded`.
    pub fn deposit(ctx: Context<Deposit>) -> Result<()> {
        instructions::deposit::handler(ctx)
    }

    /// Sender confirms the deal: vault tokens go to the receiver's ATA,
    /// vault and state are closed. `Funded` -> `Released`.
    pub fn release(ctx: Context<Release>) -> Result<()> {
        instructions::release::handler(ctx)
    }

    /// Sender cancels an unfinished deal: deposited tokens return to the
    /// sender, vault and state are closed. `Created | Funded` -> `Cancelled`.
    pub fn cancel(ctx: Context<Cancel>) -> Result<()> {
        instructions::cancel::handler(ctx)
    }
}
