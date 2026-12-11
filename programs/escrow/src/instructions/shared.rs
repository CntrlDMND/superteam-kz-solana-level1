use anchor_lang::prelude::*;
use anchor_spl::{
    token_2022::spl_token_2022::{
        extension::{BaseStateWithExtensions, ExtensionType, StateWithExtensions},
        state::Mint as SplMint,
    },
    token_interface::{self, CloseAccount, Mint, TokenAccount, TokenInterface, TransferChecked},
};

use crate::{
    error::EscrowError,
    state::{EscrowState, ESCROW_SEED},
};

/// Rejects Token-2022 mints whose extensions let a third party move, freeze
/// by default, tax or hook vault tokens. Display-only extensions are allowed.
pub fn require_supported_mint(mint: &InterfaceAccount<Mint>) -> Result<()> {
    let info = mint.to_account_info();
    if *info.owner != anchor_spl::token_2022::ID {
        // Legacy Token Program mints have no extensions.
        return Ok(());
    }
    let data = info.try_borrow_data()?;
    let state = StateWithExtensions::<SplMint>::unpack(&data)?;
    for extension in state.get_extension_types()? {
        match extension {
            ExtensionType::MetadataPointer
            | ExtensionType::TokenMetadata
            | ExtensionType::GroupPointer
            | ExtensionType::TokenGroup
            | ExtensionType::GroupMemberPointer
            | ExtensionType::TokenGroupMember
            | ExtensionType::MintCloseAuthority => {}
            _ => return err!(EscrowError::UnsupportedMintExtension),
        }
    }
    Ok(())
}

/// Moves `amount` vault tokens to `to`, signed by the escrow PDA.
pub fn transfer_from_vault<'info>(
    escrow: &Account<'info, EscrowState>,
    vault: &InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    to: &InterfaceAccount<'info, TokenAccount>,
    token_program: &Interface<'info, TokenInterface>,
    amount: u64,
) -> Result<()> {
    let deal_id = escrow.deal_id.to_le_bytes();
    let seeds: &[&[u8]] = &[
        ESCROW_SEED,
        escrow.sender.as_ref(),
        deal_id.as_ref(),
        &[escrow.bump],
    ];
    let signer_seeds = &[seeds];
    let cpi_accounts = TransferChecked {
        from: vault.to_account_info(),
        mint: mint.to_account_info(),
        to: to.to_account_info(),
        authority: escrow.to_account_info(),
    };
    let ctx = CpiContext::new_with_signer(token_program.key(), cpi_accounts, signer_seeds);
    token_interface::transfer_checked(ctx, amount, mint.decimals)
}

/// Closes the empty vault; its rent goes to `rent_to` (the sender).
pub fn close_vault<'info>(
    escrow: &Account<'info, EscrowState>,
    vault: &InterfaceAccount<'info, TokenAccount>,
    rent_to: &AccountInfo<'info>,
    token_program: &Interface<'info, TokenInterface>,
) -> Result<()> {
    let deal_id = escrow.deal_id.to_le_bytes();
    let seeds: &[&[u8]] = &[
        ESCROW_SEED,
        escrow.sender.as_ref(),
        deal_id.as_ref(),
        &[escrow.bump],
    ];
    let signer_seeds = &[seeds];
    let cpi_accounts = CloseAccount {
        account: vault.to_account_info(),
        destination: rent_to.clone(),
        authority: escrow.to_account_info(),
    };
    let ctx = CpiContext::new_with_signer(token_program.key(), cpi_accounts, signer_seeds);
    token_interface::close_account(ctx)
}
