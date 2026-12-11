# Solana Level 1 Token Starter — задание `task/01-tests`

Решение задания 1 курса Superteam KZ: тесты токен-программы на Rust + LiteSVM.
Исходный starter: [SuperteamKZ/education](https://github.com/SuperteamKZ/education) (`main` @ `25fadb0`).

Код программы не изменён. Добавлены только тесты и этот README.

## Версии

| Компонент | Версия |
|---|---|
| Anchor CLI и crates (`anchor-lang`, `anchor-spl`) | `1.1.2` |
| Solana CLI / `cargo-build-sbf` (Agave) | `3.1.10` (platform-tools `v1.52`) |
| Rust (`rust-toolchain.toml`) | `1.89.0` |
| LiteSVM | `0.10.0` |
| Token program для нового токена | Token-2022 через `anchor_spl::token_interface` |

## Как запустить

Из корня чистого checkout ветки `task/01-tests`:

```bash
anchor build --ignore-keys
cargo test --workspace --locked
```

`anchor build` кладёт программу в `target/deploy/solana_level_1_token_starter.so`, тесты загружают её в LiteSVM.
Флаг `--ignore-keys` нужен, потому что program keypair намеренно не хранится в репозитории.

## Ожидаемый результат

`anchor build --ignore-keys` завершается без ошибок. `cargo test --workspace --locked` выводит:

```
running 1 test          (unittests src/lib.rs)
test result: ok. 1 passed; 0 failed

running 3 tests         (tests/create_token.rs)
test result: ok. 3 passed; 0 failed

running 3 tests         (tests/create_token_account.rs)
test result: ok. 3 passed; 0 failed

running 3 tests         (tests/mint_tokens.rs)
test result: ok. 3 passed; 0 failed

running 10 tests        (tests/negative_scenarios.rs)
test result: ok. 10 passed; 0 failed

running 4 tests         (tests/transfer_tokens.rs)
test result: ok. 4 passed; 0 failed
```

Итого 23 интеграционных теста и 1 автогенерированный unit-тест `test_id`.

## Структура тестов

```
programs/solana-level-1-token-starter/tests/
├── common/mod.rs            # общий LiteSVM-fixture, builders инструкций, чтение состояния, проверка ошибок
├── create_token.rs
├── create_token_account.rs
├── mint_tokens.rs
├── transfer_tokens.rs
└── negative_scenarios.rs
```

Каждый тест поднимает новый `LiteSVM`, поэтому тесты независимы и детерминированы.
Состояние mint и token account читается через `anchor_spl::token_interface::{Mint, TokenAccount}`,
то есть с учётом расширений Token-2022. Ключи создаются в памяти через `Keypair::new()`.

### Позитивные тесты

| Файл | Тест | Что проверяется |
|---|---|---|
| `create_token.rs` | `creates_token_2022_mint` | владелец mint = Token-2022, `is_initialized`, `decimals = 6`, `supply = 0`, mint authority и freeze authority = `authority` |
| | `creates_mint_with_requested_decimals` | `decimals` 0 и 9 сохраняются как переданы |
| | `cannot_create_same_mint_twice` | повторный `init` того же mint отклоняется |
| `create_token_account.rs` | `creates_associated_token_account` | адрес = ATA(owner, mint, Token-2022), владелец аккаунта = Token-2022, `owner`, `mint`, `amount = 0`, нет delegate, supply не меняется |
| | `owner_does_not_need_to_sign` | payer создаёт ATA для другого владельца |
| | `cannot_create_same_token_account_twice` | повторный `init` ATA отклоняется |
| `mint_tokens.rs` | `mints_to_recipient_and_increases_supply` | баланс получателя и supply растут ровно на сумму |
| | `repeated_mints_accumulate` | несколько выпусков суммируются |
| | `supply_equals_sum_of_balances_across_recipients` | supply = сумма балансов двух получателей |
| `transfer_tokens.rs` | `moves_tokens_between_accounts_without_changing_supply` | source −amount, destination +amount, supply неизменен |
| | `transfers_entire_balance` | перевод всего баланса |
| | `transfers_back_and_forth` | переводы в обе стороны, сумма балансов = supply |
| | `transfer_above_balance_fails_and_changes_nothing` | перевод больше баланса отклоняется, состояние прежнее |

### Негативные сценарии (`negative_scenarios.rs`)

Каждый тест проверяет точный код ошибки (`InstructionError(0, Custom(code))` и строку `Error Number` в логах)
и то, что балансы и supply остались прежними.

| Сценарий | Тест | Ожидаемая ошибка |
|---|---|---|
| нулевая сумма | `mint_zero_amount_is_rejected` | `AmountMustBePositive` (6000) |
| | `transfer_zero_amount_is_rejected` | `AmountMustBePositive` (6000) |
| неверный authority | `mint_with_wrong_authority_is_rejected` | `ConstraintMintMintAuthority` (2016) |
| | `transfer_signed_by_non_owner_is_rejected` | `ConstraintTokenOwner` (2015) |
| | `mint_authority_cannot_move_holder_tokens` | `ConstraintTokenOwner` (2015) |
| | `authority_must_sign` | `AccountNotSigner` (3010) |
| другой mint | `mint_to_account_of_other_mint_is_rejected` | `ConstraintTokenMint` (2014) |
| | `transfer_to_account_of_other_mint_is_rejected` | `ConstraintTokenMint` (2014) |
| | `transfer_with_mismatched_mint_account_is_rejected` | `ConstraintTokenMint` (2014) |
| одинаковые source/destination | `transfer_to_same_account_is_rejected` | `ConstraintDuplicateMutableAccount` (2040) |

Коды Anchor в тестах берутся из `anchor_lang::error::ErrorCode`, а не записаны числами.

### Наблюдение: одинаковые source/destination

В программе есть собственная проверка `source.key() != destination.key()` с ошибкой
`SourceEqualsDestination` (6001). В Anchor 1.1.2 до неё дело не доходит: фреймворк сам
отклоняет один и тот же writable-аккаунт, переданный дважды, с ошибкой
`ConstraintDuplicateMutableAccount` (2040). Тест фиксирует фактическое поведение.
Проверка 6001 остаётся в программе как дополнительная защита.

## Архитектура программы

- `create_token(decimals)` — создаёт mint через `init` с `mint::token_program`; authority и freeze authority — подписант `authority`.
- `create_token_account()` — создаёт associated token account для `owner` (подпись владельца не нужна, платит `payer`).
- `mint_tokens(amount)` — `mint_to` через CPI; `require!(amount > 0)`, constraints `mint::authority` и `token::mint`.
- `transfer_tokens(amount)` — `transfer_checked` с `decimals` из mint; `require!(amount > 0)`, constraints `token::authority`, `token::mint`, разные source/destination.

## Безопасность

- В репозитории нет keypair, seed phrase и `.env`. `.gitignore` исключает `/target` (там `anchor build` создаёт локальный program keypair), `/.anchor`, `/.keys` и все `*.json`.
- Тестовые ключи генерируются в памяти и нигде не сохраняются.
- Подробнее — в [SECURITY.md](SECURITY.md).
