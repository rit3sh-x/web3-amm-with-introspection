import { describe, expect, it } from "vitest";
import {
    MINT_AMOUNT,
    assertTokenConservation,
    freshPool,
    lpSupply,
    sendTransaction,
    tokenBalance,
    withdrawHelper,
} from "./utils";
import { Transaction } from "@solana/web3.js";

describe("withdraw (burn + payout)", () => {
    it("burn then payout returns full share", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 300_000_000;

        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        await withdrawHelper(amm, lp, l, 0, 0);

        const cfg = await amm.ammState();
        expect(cfg.reserveA.toString()).toBe("0");
        expect(cfg.reserveB.toString()).toBe("0");
        expect(await lpSupply(amm.mintLp)).toBe(0n);
        expect(await tokenBalance(lp.ataLp)).toBe(0);

        expect(await tokenBalance(lp.ataA)).toBe(MINT_AMOUNT);
        expect(await tokenBalance(lp.ataB)).toBe(MINT_AMOUNT);
        await assertTokenConservation(amm, [lp]);
    });

    it("withdraw respects min out", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 300_000_000;

        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        await expect(
            withdrawHelper(
                amm,
                lp,
                l,
                Number.MAX_SAFE_INTEGER,
                Number.MAX_SAFE_INTEGER
            )
        ).rejects.toThrow();
    });

    it("withdraw rejects burning more LP than held", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        await expect(withdrawHelper(amm, lp, l + 1, 0, 0)).rejects.toThrow();
    });

    it("partial withdraw leaves remaining LP", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 400_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        const half = l / 2;
        await withdrawHelper(amm, lp, half, 0, 0);

        expect(await tokenBalance(lp.ataLp)).toBe(l - half);
        expect(await lpSupply(amm.mintLp)).toBe(BigInt(l - half));

        const cfg = await amm.ammState();
        expect(cfg.reserveA.toString()).toBe((l - half).toString());
        expect(cfg.reserveB.toString()).toBe((l - half).toString());
    });

    it("payout without prior burn fails", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        await expect(
            sendTransaction(
                lp.kp,
                new Transaction().add(await amm.withdrawIx(lp, 0, 0))
            )
        ).rejects.toThrow();
    });

    it("payout rejects when prior ix is not Token program", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        const prior = await amm.swapIx(lp, { atoB: {} }, 1_000, 1);
        const payout = await amm.withdrawIx(lp, 0, 0);
        await expect(
            sendTransaction(lp.kp, new Transaction().add(prior, payout))
        ).rejects.toThrow();
    });

    it("payout rejects zero burn", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        await expect(withdrawHelper(amm, lp, 0, 0, 0)).rejects.toThrow();
    });

    it("payout works with BurnChecked discriminator", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        const burn = amm.burnLpCheckedIx(lp, l);
        const payout = await amm.withdrawIx(lp, 0, 0);
        await sendTransaction(lp.kp, new Transaction().add(burn, payout));

        expect(await lpSupply(amm.mintLp)).toBe(0n);
    });

    it("two payouts after one burn fails on the second", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);

        const l = 400_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        const burn = amm.burnLpIx(lp, l / 2);
        const payout1 = await amm.withdrawIx(lp, 0, 0);
        const payout2 = await amm.withdrawIx(lp, 0, 0);

        await expect(
            sendTransaction(
                lp.kp,
                new Transaction().add(burn, payout1, payout2)
            )
        ).rejects.toThrow();
    });

    it("withdraw after swaps yields more than principal", async () => {
        const amm = await freshPool(300);

        const lp = await amm.newUser(MINT_AMOUNT, MINT_AMOUNT);
        const trader = await amm.newUser(100_000_000, 100_000_000);

        const l = 200_000_000;
        await sendTransaction(
            lp.kp,
            new Transaction().add(await amm.depositIx(lp, l, l, l))
        );

        for (let i = 0; i < 3; i++) {
            await sendTransaction(
                trader.kp,
                new Transaction().add(
                    await amm.swapIx(trader, { atoB: {} }, 6_000_000, 1)
                )
            );
            await sendTransaction(
                trader.kp,
                new Transaction().add(
                    await amm.swapIx(trader, { btoA: {} }, 6_000_000, 1)
                )
            );
        }

        const aBefore = await tokenBalance(lp.ataA);
        const bBefore = await tokenBalance(lp.ataB);
        await withdrawHelper(amm, lp, l, 0, 0);

        const aGained = (await tokenBalance(lp.ataA)) - aBefore;
        const bGained = (await tokenBalance(lp.ataB)) - bBefore;

        expect(aGained + bGained).toBeGreaterThan(2 * l);
        expect(await lpSupply(amm.mintLp)).toBe(0n);
    });
});
