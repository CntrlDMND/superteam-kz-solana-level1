use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};

use crate::{
    error::EscrowError,
    state::{EscrowState, EscrowStatus, ESCROW_SEED, VAULT_SEED},
};

#[derive(Accounts)]
pub struct Deposit<'info> {
    pub sender: Signer<'info>,
    #[account(
        mut,
        seeds = [ESCROW_SEED, sender.key().as_ref(), escrow.deal_id.to_le_bytes().as_ref()],
        bump = escrow.bump,
        has_one = sender,
        has_one = mint,
        constraint = escrow.status == EscrowStatus::Created @ EscrowError::DealNotCreated,
    )]
    pub escrow: Account<'info, EscrowState>,
    #[account(mint::token_program = token_program)]
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        mut,
        token::mint = mint,
        token::authority = sender,
        token::token_program = token_program,
    )]
    pub sender_token_account: InterfaceAccount<'info, TokenAccount>,
    #[account(
        mut,
        seeds = [VAULT_SEED, escrow.key().as_ref()],
        bump = escrow.vault_bump,
        token::mint = mint,
        token::authority = escrow,
        token::token_program = token_program,
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handler(ctx: Context<Deposit>) -> Result<()> {
    let amount = ctx.accounts.escrow.amount;
    require!(
        ctx.accounts.sender_token_account.amount >= amount,
        EscrowError::InsufficientBalance
    );

    let vault_before = ctx.accounts.vault.amount;
    let cpi_accounts = TransferChecked {
        from: ctx.accounts.sender_token_account.to_account_info(),
        mint: ctx.accounts.mint.to_account_info(),
        to: ctx.accounts.vault.to_account_info(),
        authority: ctx.accounts.sender.to_account_info(),
    };
    let cpi_context = CpiContext::new(ctx.accounts.token_program.key(), cpi_accounts);
    token_interface::transfer_checked(cpi_context, amount, ctx.accounts.mint.decimals)?;

    // The vault must have received exactly `amount` (no fees, no hooks).
    ctx.accounts.vault.reload()?;
    require!(
        ctx.accounts.vault.amount == vault_before + amount,
        EscrowError::DepositAmountMismatch
    );

    ctx.accounts.escrow.status = EscrowStatus::Funded;
    msg!("Deal {} funded", ctx.accounts.escrow.deal_id);
    Ok(())
}
