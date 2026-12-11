use anchor_lang::prelude::*;

#[error_code]
pub enum EscrowError {
    #[msg("Amount must be greater than zero")]
    AmountMustBePositive,
    #[msg("Receiver must be different from sender")]
    ReceiverIsSender,
    #[msg("Deposit is allowed only for a deal in Created status")]
    DealNotCreated,
    #[msg("Release is allowed only for a deal in Funded status")]
    DealNotFunded,
    #[msg("Cancel is allowed only for a deal in Created or Funded status")]
    DealAlreadyFinished,
    #[msg("Sender token balance is lower than the deal amount")]
    InsufficientBalance,
    #[msg("Vault did not receive exactly the deal amount")]
    DepositAmountMismatch,
    #[msg("Mint uses a Token-2022 extension that is unsafe for escrow")]
    UnsupportedMintExtension,
}
