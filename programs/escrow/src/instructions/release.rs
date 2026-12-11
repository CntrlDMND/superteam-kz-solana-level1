use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use super::shared::{close_vault, transfer_from_vault};
use crate::{
    error::EscrowError,
    state::{EscrowState, EscrowStatus, ESCROW_SEED, VAULT_SEED},
};

#[derive(Accounts)]
pub struct Release<'info> {
    /// Only the sender confirms the deal; receives the rent back.
    #[account(mut)]
    pub sender: Signer<'info>,
    pub receiver: SystemAccount<'info>,
    #[account(mint::token_program = token_program)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        seeds = [ESCROW_SEED, sender.key().as_ref(), escrow.deal_id.to_le_bytes().as_ref()],
        bump = escrow.bump,
        has_one = sender,
        has_one = receiver,
        has_one = mint,
        constraint = escrow.status == EscrowStatus::Funded @ EscrowError::DealNotFunded,
        close = sender,
    )]
    pub escrow: Account<'info, EscrowState>,
    #[account(
        mut,
        seeds = [VAULT_SEED, escrow.key().as_ref()],
        bump = escrow.vault_bump,
        token::mint = mint,
        token::authority = escrow,
        token::token_program = token_program,
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    /// Receiver's associated token account for this mint and token program.
    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = receiver,
        associated_token::token_program = token_program,
    )]
    pub receiver_token_account: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<Release>) -> Result<()> {
    let accounts = ctx.accounts;
    // The whole vault goes to the receiver, so tokens sent to the vault by
    // anyone else can never block closing it.
    let vault_amount = accounts.vault.amount;
    transfer_from_vault(
        &accounts.escrow,
        &accounts.vault,
        &accounts.mint,
        &accounts.receiver_token_account,
        &accounts.token_program,
        vault_amount,
    )?;
    close_vault(
        &accounts.escrow,
        &accounts.vault,
        &accounts.sender.to_account_info(),
        &accounts.token_program,
    )?;
    accounts.escrow.status = EscrowStatus::Released;
    msg!("Deal {} released", accounts.escrow.deal_id);
    // `close = sender` closes the state after this handler returns.
    Ok(())
}
