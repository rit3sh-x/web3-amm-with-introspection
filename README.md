# AMM Anchor program

A constant-product AMM where **withdraw is split into two instructions**: an SPL Token `Burn` of LP tokens, followed by a payout instruction that uses **instruction introspection** (the Solana `Instructions` sysvar) to verify the burn before paying out underlying tokens.

## Architecture

```mermaid
flowchart LR
    Client[Client / UI]
    RPC[(Solana RPC)]
    subgraph Chain
      Program[AMM Program]
      Config[(Config PDA)]
      MintLp[(LP Mint PDA)]
      VaultA[(Vault A)]
      VaultB[(Vault B)]
      SplToken[(SPL Token Program)]
      Sysvar[(Instructions Sysvar)]
    end

    Client -->|submit tx| RPC
    RPC --> Program
    Program --> Config
    Program --> VaultA
    Program --> VaultB
    Program -- mint LP --> MintLp
    Client -- burn LP --> SplToken
    Program -- reads prior ix --> Sysvar
```

## Program instructions

- `init`: create the `Config` PDA, the LP mint PDA (`config` is the mint authority), and the two token vaults. `fee` is in bps, `authority` is an optional admin key.
- `deposit`: take tokens A and B and mint LP tokens. First deposit (`mint_lp.supply == 0`) takes `(max_x, max_y)` as the initial reserves and mints `amount` LP. Subsequent deposits compute proportional `(x, y)` from current reserves and current `mint_lp.supply`, validated against the caller's caps.
- `swap`: `direction` is `AtoB` or `BtoA`. Reserves grow by the full input amount; output is computed using the fee-adjusted input. The fee portion stays in the reserve, so `k = reserve_a * reserve_b` grows with every swap. `min` is the minimum acceptable output (slippage).
- `withdraw` (payout-only): this is the introspection step. It loads the previous instruction from the `Instructions` sysvar and verifies it was an SPL Token `Burn` or `BurnChecked` of the caller's LP tokens on this pool's LP mint. From the burned amount and the LP supply just before the burn, it computes the proportional `(amount_a, amount_b)` from reserves, validates against `min_x` / `min_y`, decrements reserves, and transfers tokens to the caller. **It never burns anything itself.**
- `set_locked`: admin pause/unpause deposits, withdrawals, and swaps.
- `set_fee`: admin update the swap fee (bps).
- `set_authority`: admin transfer or renounce admin authority.

## Withdraw protocol — burn then payout

A withdraw is **one transaction with two instructions**, in this order:

1. `SPL_Token.Burn { account: user_ata_lp, mint: mint_lp, owner: user, amount: N }`
2. `amm.withdraw { min_x, min_y }`

The `amm.withdraw` instruction reads the `Instructions` sysvar, fetches the instruction at `current_index - 1`, and enforces:

| Check                                       | Why                                                          |
| ------------------------------------------- | ------------------------------------------------------------ |
| `program_id == SPL Token`                   | the burn must be the canonical SPL burn — not arbitrary code |
| `data[0] == 8` (Burn) or `15` (BurnChecked) | discriminator matches a real burn ix                         |
| `accounts[1] == config.mint_lp`             | tokens burned are this pool's LP tokens                      |
| `accounts[2] == user` (signer)              | the burner is the same caller asking for payout              |
| `burned > 0`                                | nothing-burned ⇒ nothing to pay out                          |

SPL Token enforces that `accounts[0].mint == accounts[1]` and that `accounts[2]` signed the burn, so the LP tokens were genuinely destroyed by the caller — we don't need to re-verify those.

The LP supply _before the burn_ is recovered as `mint_lp.supply + burned`, because at the time the payout instruction runs, the burn has already executed.

## How it works

### Deposit

```mermaid
flowchart TD
    A[User submits deposit&#40;amount, max_x, max_y&#41;] --> B{lp_mint.supply == 0?}
    B -- yes --> C[reserves := &#40;max_x, max_y&#41;<br/>lp_minted := amount]
    B -- no --> D["x = reserve_a * amount / supply<br/>y = reserve_b * amount / supply"]
    D --> E{x <= max_x and y <= max_y?}
    E -- no --> F[Err: SlippageExceeded]
    E -- yes --> G[transfer x, y from user to vaults]
    C --> G
    G --> H[reserves += &#40;x, y&#41;<br/>mint amount LP to user_lp ATA]
```

### Swap

```mermaid
flowchart TD
    A[Trader sends amount of input side] --> B[after_fee = amount * &#40;10000 - fee&#41; / 10000]
    B --> C["delta_out = floor&#40;after_fee * out_reserve / &#40;in_reserve + after_fee&#41;&#41;"]
    C --> D{delta_out >= min?}
    D -- no --> E[Err: SlippageExceeded]
    D -- yes --> F[in_reserve += amount &#40;full, including fee&#41;<br/>out_reserve -= delta_out]
    F --> G[transfer amount in, delta_out out<br/>k grows: fee stays in pool]
```

### Withdraw (burn + introspected payout)

```mermaid
flowchart TD
    A[User builds tx with two ixs] --> B[ix 0: SPL Token Burn N LP]
    B --> C[ix 1: amm.withdraw &#40;min_x, min_y&#41;]
    C --> D[Load Instructions sysvar]
    D --> E["prev = ix at &#40;current_index - 1&#41;"]
    E --> F{prev.program_id == SPL Token<br/>prev.data is Burn / BurnChecked<br/>prev.mint == mint_lp<br/>prev.owner == user}
    F -- no --> G[Err: MissingBurnInstruction / InvalidBurn*]
    F -- yes --> H[burned = parse u64 from prev.data<br/>supply_before = mint_lp.supply + burned]
    H --> I["amount_a = burned * reserve_a / supply_before<br/>amount_b = burned * reserve_b / supply_before"]
    I --> J{amount_a >= min_x and amount_b >= min_y?}
    J -- no --> K[Err: SlippageExceeded]
    J -- yes --> L[reserves -= &#40;amount_a, amount_b&#41;<br/>transfer from vaults to user]
```

## Running tests

```sh
# Run TypeScript tests
anchor test

# Run LiteSVM tests
anchor run testsvm
```
