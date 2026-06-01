pub mod utils;

use amm::{error::AmmError, SwapDirection};
use utils::*;

#[test]
fn burn_then_payout_returns_full_share() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    assert_ok(withdraw_helper(&mut svm, &amm, &lp, l, 0, 0));

    let cfg = amm_state(&svm, &amm.config);
    assert_eq!(cfg.reserve_a, 0);
    assert_eq!(cfg.reserve_b, 0);
    assert_eq!(lp_supply(&svm, &amm.mint_lp), 0);
    assert_eq!(token_balance(&svm, &lp.ata_lp), 0);

    assert_eq!(token_balance(&svm, &lp.ata_a), MINT_AMOUNT);
    assert_eq!(token_balance(&svm, &lp.ata_b), MINT_AMOUNT);
    assert_token_conservation(&svm, &amm, &[&lp]);
}

#[test]
fn partial_withdraw_leaves_remaining_lp() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 400_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let half = l.checked_div(2).unwrap();
    assert_ok(withdraw_helper(&mut svm, &amm, &lp, half, 0, 0));

    assert_eq!(token_balance(&svm, &lp.ata_lp), l - half);
    assert_eq!(lp_supply(&svm, &amm.mint_lp), l - half);

    let cfg = amm_state(&svm, &amm.config);
    assert_eq!(cfg.reserve_a, l - half);
    assert_eq!(cfg.reserve_b, l - half);
}

#[test]
fn withdraw_respects_min_out() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let result = withdraw_helper(&mut svm, &amm, &lp, l, u64::MAX, u64::MAX);
    assert_error(result, AmmError::SlippageExceeded);
}

#[test]
fn payout_without_prior_burn_fails() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 200_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let result = send_instruction(&mut svm, &lp.kp, amm.withdraw_ix(&lp, 0, 0));
    assert_error(result, AmmError::MissingBurnInstruction);
}

#[test]
fn payout_rejects_when_prior_ix_is_not_token_program() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 100_000_000, 100_000_000);

    let l = 200_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));
    let _ = trader;

    let prior = amm.swap_ix(&lp, SwapDirection::AtoB, 1_000, 1);
    let payout = amm.withdraw_ix(&lp, 0, 0);
    let result = send_instructions(&mut svm, &lp.kp, &[prior, payout]);
    assert_error(result, AmmError::InvalidBurnProgram);
}

#[test]
fn payout_rejects_zero_burn() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 200_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let result = withdraw_helper(&mut svm, &amm, &lp, 0, 0, 0);
    assert_error(result, AmmError::InvalidAmount);
}

#[test]
fn payout_uses_burn_checked_ix() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 200_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let burn_ix = amm.burn_lp_checked_ix(&lp, l);
    let payout_ix = amm.withdraw_ix(&lp, 0, 0);
    assert_ok(send_instructions(&mut svm, &lp.kp, &[burn_ix, payout_ix]));

    assert_eq!(lp_supply(&svm, &amm.mint_lp), 0);
}

#[test]
fn double_payout_after_single_burn_fails() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);

    let l = 400_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let burn = amm.burn_lp_ix(&lp, l / 2);
    let payout1 = amm.withdraw_ix(&lp, 0, 0);
    let payout2 = amm.withdraw_ix(&lp, 0, 0);
    let result = send_instructions(&mut svm, &lp.kp, &[burn, payout1, payout2]);
    assert_error(result, AmmError::InvalidBurnProgram);
}

#[test]
fn withdraw_yields_more_than_deposit_after_swaps() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 100_000_000, 100_000_000);

    let l = 200_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    for _ in 0..3 {
        assert_ok(send_instruction(
            &mut svm,
            &trader.kp,
            amm.swap_ix(&trader, SwapDirection::AtoB, 6_000_000, 1),
        ));
        assert_ok(send_instruction(
            &mut svm,
            &trader.kp,
            amm.swap_ix(&trader, SwapDirection::BtoA, 6_000_000, 1),
        ));
    }

    let a_before = token_balance(&svm, &lp.ata_a);
    let b_before = token_balance(&svm, &lp.ata_b);
    assert_ok(withdraw_helper(&mut svm, &amm, &lp, l, 0, 0));

    let a_gained = token_balance(&svm, &lp.ata_a)
        .checked_sub(a_before)
        .unwrap();
    let b_gained = token_balance(&svm, &lp.ata_b)
        .checked_sub(b_before)
        .unwrap();

    let total_gained = a_gained as u128 + b_gained as u128;
    let total_principal = 2u128 * l as u128;
    assert!(
        total_gained > total_principal,
        "LP should get back more than deposited after swaps: gained={total_gained} principal={total_principal}"
    );
    assert_eq!(lp_supply(&svm, &amm.mint_lp), 0);
}
