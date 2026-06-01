pub mod utils;

use amm::{error::AmmError, SwapDirection};
use utils::*;

#[test]
fn swap_a_to_b_preserves_k_and_grows_with_fee() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 100_000_000, 0);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let k_before = amm.k(&svm).unwrap();
    let amount_in = 10_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::AtoB, amount_in, 1),
    ));

    let cfg = amm_state(&svm, &amm.config);
    let k_after = amm.k(&svm).unwrap();
    assert!(
        k_after > k_before,
        "V2 fees should grow k: before={k_before} after={k_after}"
    );

    let got_b = token_balance(&svm, &trader.ata_b);
    assert!(got_b > 0);
    assert_eq!(token_balance(&svm, &trader.ata_a), 100_000_000 - amount_in);

    assert_eq!(token_balance(&svm, &amm.vault_a), cfg.reserve_a);
    assert_eq!(token_balance(&svm, &amm.vault_b), cfg.reserve_b);
    assert_eq!(cfg.reserve_a, l + amount_in);
    assert_eq!(cfg.reserve_b, l - got_b);
    assert_token_conservation(&svm, &amm, &[&lp, &trader]);
}

#[test]
fn swap_b_to_a_works() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 0, 100_000_000);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let amount_in = 10_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::BtoA, amount_in, 1),
    ));

    assert!(token_balance(&svm, &trader.ata_a) > 0);
    assert_eq!(token_balance(&svm, &trader.ata_b), 90_000_000);
    assert_token_conservation(&svm, &amm, &[&lp, &trader]);
}

#[test]
fn swap_respects_min_out() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 100_000_000, 0);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let result = send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::BtoA, 10_000_000, u64::MAX),
    );
    assert_error(result, AmmError::SlippageExceeded);
}

#[test]
fn swap_rejects_zero_amount() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 100_000_000, 0);

    let l = 300_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let result = send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::BtoA, 0, 0),
    );
    assert_error(result, AmmError::InvalidAmount);
}

#[test]
fn swap_rejects_without_liquidity() {
    let (mut svm, mut amm) = fresh_pool(300);
    let trader = amm.new_user(&mut svm, 100_000_000, 100_000_000);

    let result = send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::AtoB, 1_000, 1),
    );
    assert_error(result, AmmError::NoLiquidity);
}

#[test]
fn swap_btoa_must_not_decrease_k() {
    let (mut svm, mut amm) = fresh_pool(300);
    let lp = amm.new_user(&mut svm, MINT_AMOUNT, MINT_AMOUNT);
    let trader = amm.new_user(&mut svm, 0, 100_000_000);

    let l = 400_000_000u64;
    assert_ok(send_instruction(
        &mut svm,
        &lp.kp,
        amm.deposit_ix(&lp, l, l, l),
    ));

    let k_before = amm.k(&svm).unwrap();
    assert_ok(send_instruction(
        &mut svm,
        &trader.kp,
        amm.swap_ix(&trader, SwapDirection::BtoA, 8_000_000, 1),
    ));
    let k_after = amm.k(&svm).unwrap();
    assert!(
        k_after >= k_before,
        "BtoA swap leaked value: k_before={k_before} k_after={k_after}"
    );
}
