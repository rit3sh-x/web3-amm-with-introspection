use anchor_lang::prelude::*;
use anchor_spl::{
    token::Mint as LpMint,
    token_interface::{transfer_checked, Mint, TokenAccount, TokenInterface, TransferChecked},
};
use solana_instructions_sysvar::{
    load_current_index_checked, load_instruction_at_checked, ID as INSTRUCTIONS_SYSVAR_ID,
};

use crate::{
    constants::{CONFIG_SEED, LP_SEED},
    error::AmmError,
    state::{Config, Side},
    utils::cpmm::narrow_u64,
};

const BURN_DISCRIMINATOR: u8 = 8;
const BURN_CHECKED_DISCRIMINATOR: u8 = 15;

#[derive(Accounts)]
pub struct Withdraw<'info> {
    #[account(mut)]
    pub user: Signer<'info>,

    #[account(
        constraint = mint_a.key() < mint_b.key() @ AmmError::InvalidMintOrder,
        mint::token_program = token_program
    )]
    pub mint_a: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        mint::token_program = token_program
    )]
    pub mint_b: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        mut,
        associated_token::mint = mint_a,
        associated_token::authority = config,
        associated_token::token_program = token_program,
    )]
    pub vault_a: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        mut,
        associated_token::mint = mint_b,
        associated_token::authority = config,
        associated_token::token_program = token_program,
    )]
    pub vault_b: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        mut,
        has_one = mint_a,
        has_one = mint_b,
        has_one = mint_lp,
        seeds = [CONFIG_SEED, config.seed.to_le_bytes().as_ref()],
        bump = config.config_bump,
    )]
    pub config: Box<Account<'info, Config>>,

    #[account(
        seeds = [LP_SEED, config.key().as_ref()],
        bump = config.lp_bump,
    )]
    pub mint_lp: Box<Account<'info, LpMint>>,

    #[account(
        mut,
        associated_token::mint = mint_a,
        associated_token::authority = user,
        associated_token::token_program = token_program,
    )]
    pub user_a: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        mut,
        associated_token::mint = mint_b,
        associated_token::authority = user,
        associated_token::token_program = token_program,
    )]
    pub user_b: Box<InterfaceAccount<'info, TokenAccount>>,

    /// CHECK: address-validated; read by instruction introspection only.
    #[account(address = INSTRUCTIONS_SYSVAR_ID)]
    pub instructions_sysvar: UncheckedAccount<'info>,

    pub token_program: Interface<'info, TokenInterface>,
}

impl<'info> Withdraw<'info> {
    pub fn withdraw(&mut self, min_a: u64, min_b: u64) -> Result<()> {
        require!(!self.config.locked, AmmError::PoolLocked);

        let burned = self.verify_prior_burn()?;
        require!(burned > 0, AmmError::InvalidAmount);

        let post_burn_supply = self.mint_lp.supply;
        let supply_before = (post_burn_supply as u128)
            .checked_add(burned as u128)
            .ok_or(error!(AmmError::MathOverflow))?;
        require!(supply_before > 0, AmmError::NoLiquidity);
        require!(
            self.config.reserve_a > 0 || self.config.reserve_b > 0,
            AmmError::NoLiquidity
        );

        let amount_a = proportional_share(burned, self.config.reserve_a, supply_before)?;
        let amount_b = proportional_share(burned, self.config.reserve_b, supply_before)?;

        require!(
            amount_a >= min_a && amount_b >= min_b,
            AmmError::SlippageExceeded
        );

        self.config.reserve_a = self
            .config
            .reserve_a
            .checked_sub(amount_a)
            .ok_or(error!(AmmError::MathOverflow))?;
        self.config.reserve_b = self
            .config
            .reserve_b
            .checked_sub(amount_b)
            .ok_or(error!(AmmError::MathOverflow))?;

        self.withdraw_tokens(Side::A, amount_a)?;
        self.withdraw_tokens(Side::B, amount_b)
    }

    fn verify_prior_burn(&self) -> Result<u64> {
        let ix_sysvar = self.instructions_sysvar.to_account_info();
        let current_index = load_current_index_checked(&ix_sysvar)
            .map_err(|_| error!(AmmError::MissingBurnInstruction))?
            as usize;
        require!(current_index > 0, AmmError::MissingBurnInstruction);

        let prev_ix = load_instruction_at_checked(current_index - 1, &ix_sysvar)
            .map_err(|_| error!(AmmError::MissingBurnInstruction))?;

        require_keys_eq!(
            prev_ix.program_id,
            anchor_spl::token::ID,
            AmmError::InvalidBurnProgram
        );

        let burned = parse_burn_amount(&prev_ix.data)?;

        require!(prev_ix.accounts.len() >= 3, AmmError::InvalidBurnIxData);
        require_keys_eq!(
            prev_ix.accounts[1].pubkey,
            self.mint_lp.key(),
            AmmError::BurnMintMismatch
        );
        require_keys_eq!(
            prev_ix.accounts[2].pubkey,
            self.user.key(),
            AmmError::BurnOwnerMismatch
        );
        require!(prev_ix.accounts[2].is_signer, AmmError::BurnOwnerMismatch);

        Ok(burned)
    }

    fn withdraw_tokens(&self, side: Side, amount: u64) -> Result<()> {
        if amount == 0 {
            return Ok(());
        }

        let (from, to, mint, decimals) = match side {
            Side::A => (
                self.vault_a.to_account_info(),
                self.user_a.to_account_info(),
                self.mint_a.to_account_info(),
                self.mint_a.decimals,
            ),
            Side::B => (
                self.vault_b.to_account_info(),
                self.user_b.to_account_info(),
                self.mint_b.to_account_info(),
                self.mint_b.decimals,
            ),
        };

        let signer_seeds: &[&[&[u8]]] = &[&[
            CONFIG_SEED,
            &self.config.seed.to_le_bytes(),
            &[self.config.config_bump],
        ]];

        let cpi_accounts = TransferChecked {
            from,
            to,
            authority: self.config.to_account_info(),
            mint,
        };

        let cpi_ctx =
            CpiContext::new_with_signer(self.token_program.key(), cpi_accounts, signer_seeds);

        transfer_checked(cpi_ctx, amount, decimals)
    }
}

fn proportional_share(burned: u64, reserve: u64, supply_before: u128) -> Result<u64> {
    let product = (burned as u128)
        .checked_mul(reserve as u128)
        .ok_or(error!(AmmError::MathOverflow))?;
    let share = product
        .checked_div(supply_before)
        .ok_or(error!(AmmError::MathOverflow))?;
    narrow_u64(share).map_err(|e| {
        let amm_err = AmmError::from(e);
        error!(amm_err)
    })
}

fn parse_burn_amount(data: &[u8]) -> Result<u64> {
    if data.is_empty() {
        return err!(AmmError::InvalidBurnIxData);
    }
    match data[0] {
        BURN_DISCRIMINATOR | BURN_CHECKED_DISCRIMINATOR => {}
        _ => return err!(AmmError::InvalidBurnIxData),
    }
    if data.len() < 9 {
        return err!(AmmError::InvalidBurnIxData);
    }
    let mut amount_bytes = [0u8; 8];
    amount_bytes.copy_from_slice(&data[1..9]);
    Ok(u64::from_le_bytes(amount_bytes))
}
