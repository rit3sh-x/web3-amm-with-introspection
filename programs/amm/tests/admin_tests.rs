pub mod utils;

use amm::{error::AmmError, SwapDirection};
use solana_keypair::Keypair;
use solana_signer::Signer;
use utils::*;

#[test]
fn lock_blocks_ops_and_unlock_restores() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_locked_ix(amm.initializer.pubkey(), true),
    ));
    assert!(amm_state(&svm, &amm.config).locked);

    let result = send_instruction(&mut svm, &lp.kp, amm.deposit_ix(&lp, 1, 1, 1));
    assert_error(result, AmmError::PoolLocked);

    let result = send_instruction(
        &mut svm,
        &lp.kp,
        amm.swap_ix(&lp, SwapDirection::AtoB, 1_000, 1),
    );
    assert_error(result, AmmError::PoolLocked);

    let result = withdraw_helper(&mut svm, &amm, &lp, 1, 0, 0);
    assert_error(result, AmmError::PoolLocked);

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_locked_ix(amm.initializer.pubkey(), false),
    ));
    assert!(!amm_state(&svm, &amm.config).locked);

    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.swap_ix(&lp, SwapDirection::AtoB, 1_000, 1),
    ));
}

#[test]
fn set_locked_rejects_non_authority() {
    let (mut svm, amm) = fresh_pool(300);
    let attacker = Keypair::new();
    airdrop_to_user(&mut svm, &attacker.pubkey());

    let result = send_instruction(
        &mut svm,
        &attacker,
        amm.set_locked_ix(attacker.pubkey(), true),
    );
    assert_error(result, AmmError::Unauthorized);
    assert!(!amm_state(&svm, &amm.config).locked);
}

#[test]
fn set_locked_on_authorityless_pool_fails() {
    let mut svm = init_svm();
    let amm = AmmAccounts::new(&mut svm, generate_seed());

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.init_ix(300, None),
    ));

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_locked_ix(amm.initializer.pubkey(), true),
    );
    assert_error(result, AmmError::NoAuthority);
}

#[test]
fn set_fee_updates_fee() {
    let (mut svm, amm) = fresh_pool(300);
    assert_eq!(amm_state(&svm, &amm.config).fee, 300);

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_fee_ix(amm.initializer.pubkey(), 50),
    ));
    assert_eq!(amm_state(&svm, &amm.config).fee, 50);
}

#[test]
fn set_fee_rejects_non_authority() {
    let (mut svm, amm) = fresh_pool(300);
    let attacker = Keypair::new();
    airdrop_to_user(&mut svm, &attacker.pubkey());

    let result = send_instruction(&mut svm, &attacker, amm.set_fee_ix(attacker.pubkey(), 100));
    assert_error(result, AmmError::Unauthorized);
    assert_eq!(amm_state(&svm, &amm.config).fee, 300);
}

#[test]
fn set_fee_rejects_at_or_above_max() {
    let (mut svm, amm) = fresh_pool(300);
    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_fee_ix(amm.initializer.pubkey(), 10_000),
    );
    assert_error(result, AmmError::InvalidFee);
    assert_eq!(amm_state(&svm, &amm.config).fee, 300);
}

#[test]
fn set_fee_rejects_authorityless_pool() {
    let mut svm = init_svm();
    let amm = AmmAccounts::new(&mut svm, generate_seed());
    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.init_ix(300, None),
    ));

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_fee_ix(amm.initializer.pubkey(), 100),
    );
    assert_error(result, AmmError::NoAuthority);
}

#[test]
fn set_fee_applies_to_next_swap() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 500_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let amount_in = 10_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::AtoB, amount_in, 1),
    ));

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_fee_ix(amm.initializer.pubkey(), 900),
    ));
    assert_eq!(amm_state(&svm, &amm.config).fee, 900);

    assert_ok(send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::AtoB, amount_in, 1),
    ));
}

#[test]
fn set_authority_transfers_to_new_keypair() {
    let (mut svm, amm) = fresh_pool(300);
    let new_authority = Keypair::new();
    airdrop_to_user(&mut svm, &new_authority.pubkey());

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_authority_ix(amm.initializer.pubkey(), Some(new_authority.pubkey())),
    ));
    assert_eq!(
        amm_state(&svm, &amm.config).authority,
        Some(new_authority.pubkey())
    );

    assert_ok(send_instruction(
        &mut svm,
        &new_authority,
        amm.set_fee_ix(new_authority.pubkey(), 50),
    ));
    assert_eq!(amm_state(&svm, &amm.config).fee, 50);

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_locked_ix(amm.initializer.pubkey(), true),
    );
    assert_error(result, AmmError::Unauthorized);
}

#[test]
fn set_authority_rejects_non_authority() {
    let (mut svm, amm) = fresh_pool(300);
    let attacker = Keypair::new();
    airdrop_to_user(&mut svm, &attacker.pubkey());

    let result = send_instruction(
        &mut svm,
        &attacker,
        amm.set_authority_ix(attacker.pubkey(), Some(attacker.pubkey())),
    );
    assert_error(result, AmmError::Unauthorized);
    assert_eq!(
        amm_state(&svm, &amm.config).authority,
        Some(amm.initializer.pubkey())
    );
}

#[test]
fn set_authority_renounces_when_none() {
    let (mut svm, amm) = fresh_pool(300);

    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_authority_ix(amm.initializer.pubkey(), None),
    ));
    assert_eq!(amm_state(&svm, &amm.config).authority, None);

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_fee_ix(amm.initializer.pubkey(), 50),
    );
    assert_error(result, AmmError::NoAuthority);

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_locked_ix(amm.initializer.pubkey(), true),
    );
    assert_error(result, AmmError::NoAuthority);
}

#[test]
fn set_authority_rejects_authorityless_pool() {
    let mut svm = init_svm();
    let amm = AmmAccounts::new(&mut svm, generate_seed());
    assert_ok(send_instruction(
        &mut svm,
        &amm.initializer,
        amm.init_ix(300, None),
    ));

    let result = send_instruction(
        &mut svm,
        &amm.initializer,
        amm.set_authority_ix(amm.initializer.pubkey(), Some(amm.initializer.pubkey())),
    );
    assert_error(result, AmmError::NoAuthority);
}
