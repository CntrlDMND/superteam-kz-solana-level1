use anchor_lang::prelude::*;

pub const ESCROW_SEED: &[u8] = b"escrow";
pub const VAULT_SEED: &[u8] = b"vault";

/// One escrow deal. Address: PDA of `[b"escrow", sender, deal_id (u64 LE)]`.
#[account]
#[derive(InitSpace, Debug)]
pub struct EscrowState {
    pub sender: Pubkey,
    pub receiver: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub deal_id: u64,
    /// Bump of this state PDA.
    pub bump: u8,
    /// Bump of the vault PDA `[b"vault", escrow]`.
    pub vault_bump: u8,
    pub status: EscrowStatus,
}

/// Deal lifecycle. `Released` and `Cancelled` are terminal: the instruction
/// that sets them also closes the state, so no instruction can run again.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace, Debug)]
pub enum EscrowStatus {
    Created,
    Funded,
    Released,
    Cancelled,
}
