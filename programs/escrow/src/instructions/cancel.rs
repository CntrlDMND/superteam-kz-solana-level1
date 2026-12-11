use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use super::shared::{close_vault, transfer_from_vault};
use crate::{
    error::EscrowError,
    state::{EscrowState, EscrowStatus, ESCROW_SEED, VAULT_SEED},
};

#[derive(Accounts)]
pub struct Cancel<'info> {
    /// Only the sender cancels; receives tokens and rent back.
    #[account(mut)]
    pub sender: Signer<'info>,
    #[account(mint::token_program = token_program)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        seeds = [ESCROW_SEED, sender.key().as_ref(), escrow.deal_id.to_le_bytes().as_ref()],
        bump = escrow.bump,
        has_one = sender,
        has_one = mint,
        constraint = matches!(escrow.status, EscrowStatus::Created | EscrowStatus::Funded)
            @ EscrowError::DealAlreadyFinished,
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
    #[account(
        mut,
        token::mint = mint,
        token::authority = sender,
        token::token_program = token_program,
    )]
    pub sender_token_account: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<Cancel>) -> Result<()> {
    let accounts = ctx.accounts;
    let vault_amount = accounts.vault.amount;
    if vault_amount > 0 {
        transfer_from_vault(
            &accounts.escrow,
            &accounts.vault,
            &accounts.mint,
            &accounts.sender_token_account,
            &accounts.token_program,
            vault_amount,
        )?;
    }
    close_vault(
        &accounts.escrow,
        &accounts.vault,
        &accounts.sender.to_account_info(),
        &accounts.token_program,
    )?;
    accounts.escrow.status = EscrowStatus::Cancelled;
    msg!("Deal {} cancelled", accounts.escrow.deal_id);
    Ok(())
}
