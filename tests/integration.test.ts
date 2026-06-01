import { describe, expect, it } from "vitest";
import {
    MINT_AMOUNT,
    Trade,
    assertTokenConservation,
    depositHelper,
    freshPool,
    lpSupply,
    sendTransaction,
    tokenBalance,
    withdrawHelper,
} from "./utils";
import { Transaction } from "@solana/web3.js";

describe("integration", () => {
    it("multi user trading conserves tokens", async () => {
        const amm = await freshPool(300);

        const lp1 = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const lp2 = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const alice = await amm.newUser(200_000_000, 200_000_000);
        const bob = await amm.newUser(200_000_000, 200_000_000);

        const l0 = 400_000_000;
        await sendTransaction(
            lp1.kp,
            new Transaction().add(await amm.depositIx(lp1, l0, l0, l0))
        );

        const l1 = 150_000_000;
        await sendTransaction(
            lp2.kp,
            new Transaction().add(await amm.depositIx(lp2, l1, l1 * 2, l1 * 2))
        );
        expect(await lpSupply(amm.mintLp)).toBe(BigInt(l0 + l1));

        const trades: Array<Trade> = [
            [alice, { atoB: {} }, 12_000_000],
            [bob, { btoA: {} }, 8_000_000],
            [alice, { btoA: {} }, 5_000_000],
            [bob, { atoB: {} }, 17_000_000],
            [alice, { atoB: {} }, 3_000_000],
            [bob, { btoA: {} }, 9_000_000],
        ];

        const all = [lp1, lp2, alice, bob];
        for (const t of trades) {
            const [trader, dir, amt] = t;
            await sendTransaction(
                trader.kp,
                new Transaction().add(await amm.swapIx(trader, dir, amt, 1))
            );
            await assertTokenConservation(amm, all);
        }

        const lp1Lp = await tokenBalance(lp1.ataLp);
        const lp2Lp = await tokenBalance(lp2.ataLp);

        await withdrawHelper(amm, lp1, lp1Lp, 0, 0);
        await withdrawHelper(amm, lp2, lp2Lp, 0, 0);

        expect(await lpSupply(amm.mintLp)).toBe(0n);
        await assertTokenConservation(amm, all);
    });

    it("multi trader atob flow earns LP fees", async () => {
        const amm = await freshPool(300);

        const lp1 = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const lp2 = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const alice = await amm.newUser(300_000_000, 0);
        const bob = await amm.newUser(300_000_000, 0);

        const l0 = 400_000_000;
        await sendTransaction(
            lp1.kp,
            new Transaction().add(await amm.depositIx(lp1, l0, l0, l0))
        );

        const l1 = 150_000_000;
        await sendTransaction(
            lp2.kp,
            new Transaction().add(await amm.depositIx(lp2, l1, l1 * 2, l1 * 2))
        );

        const trades = [
            12_000_000, 17_000_000, 3_000_000, 9_000_000, 21_000_000,
        ];
        let k = await amm.k();
        for (const amt of trades) {
            await sendTransaction(
                alice.kp,
                new Transaction().add(
                    await amm.swapIx(alice, { atoB: {} }, amt, 1)
                )
            );
            const kNew = await amm.k();
            expect(kNew).toBeGreaterThanOrEqual(k);
            k = kNew;
        }

        const all = [lp1, lp2, alice, bob];
        await assertTokenConservation(amm, all);

        const lp1Lp = await tokenBalance(lp1.ataLp);
        const lp2Lp = await tokenBalance(lp2.ataLp);

        await withdrawHelper(amm, lp1, lp1Lp, 0, 0);
        await withdrawHelper(amm, lp2, lp2Lp, 0, 0);

        expect(await lpSupply(amm.mintLp)).toBe(0n);
        await assertTokenConservation(amm, all);

        const lp_total_now =
            (await tokenBalance(lp1.ataA)) +
            (await tokenBalance(lp1.ataB)) +
            (await tokenBalance(lp2.ataA)) +
            (await tokenBalance(lp2.ataB));
        const lp_principal = 4 * MINT_AMOUNT;
        expect(lp_total_now).toBeGreaterThan(lp_principal);
    });

    it("proportional payout matches liquidity share", async () => {
        const amm = await freshPool(300);

        const lpBig = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const lpSmall = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const trader = await amm.newUser(200_000_000, 200_000_000);

        const bigL = 300_000_000;
        const smallL = 100_000_000;

        await depositHelper(amm, lpBig, bigL);
        await depositHelper(amm, lpSmall, smallL);

        for (let i = 0; i < 6; i++) {
            await sendTransaction(
                trader.kp,
                new Transaction().add(
                    await amm.swapIx(trader, { atoB: {} }, 5_000_000, 1)
                )
            );
            await sendTransaction(
                trader.kp,
                new Transaction().add(
                    await amm.swapIx(trader, { btoA: {} }, 5_000_000, 1)
                )
            );
        }

        const bigABefore = await tokenBalance(lpBig.ataA);
        const bigBBefore = await tokenBalance(lpBig.ataB);
        const smallABefore = await tokenBalance(lpSmall.ataA);
        const smallBBefore = await tokenBalance(lpSmall.ataB);

        await withdrawHelper(amm, lpBig, bigL, 0, 0);
        await withdrawHelper(amm, lpSmall, smallL, 0, 0);

        const bigA = (await tokenBalance(lpBig.ataA)) - bigABefore;
        const bigB = (await tokenBalance(lpBig.ataB)) - bigBBefore;
        const smallA = (await tokenBalance(lpSmall.ataA)) - smallABefore;
        const smallB = (await tokenBalance(lpSmall.ataB)) - smallBBefore;

        const ratioA = bigA / smallA;
        const ratioB = bigB / smallB;
        const expected = bigL / smallL;

        expect(Math.abs(ratioA - expected)).toBeLessThan(0.05);
        expect(Math.abs(ratioB - expected)).toBeLessThan(0.05);
    });
});
