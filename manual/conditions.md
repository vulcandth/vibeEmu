## Breakpoint conditions

A breakpoint tests the machine before the CPU executes the instruction.
An empty condition stops on every visit.

1. Select an instruction.
2. Press **Shift+F2**.
3. Enter a comparison in **Break if**.
4. Select **Apply**.

Use **Condition syntax** to view the reference in the editor.
If a label starts at the exact address and the bank is unambiguous, the title includes its name.
To edit a rule in the list, select **if**. Editing a disabled rule leaves it disabled.

**F2** switches a breakpoint on or off without deleting its condition.
After a breakpoint, **Run** lets the CPU execute the instruction once.
The rule can stop the CPU again on its next visit.

### Syntax

```text
source comparison number
source & mask comparison number
```

The mask is optional.
Use `&&` between comparisons when all of them must match.
A condition can have up to 256 characters.

```text
LY = 123 && A & %11 = 1
```

The first comparison selects scanline 123.
The second selects the low two bits of A and compares them with binary `01`.
For example, `A = $05` satisfies the second comparison. `A = $06` does not.

### Integer literals

A bare number is decimal. These forms follow the [RGBASM integer prefixes](https://rgbds.gbdev.io/docs/v1.0.4/rgbasm.5#Numeric_literals).

| Base | Prefix | Examples for the value 13 |
| --- | --- | --- |
| Decimal | None | `13` |
| Hexadecimal | `$` or `0x` | `$0D`, `0x0d` |
| Binary | `%` or `0b` | `%0000_1101`, `0b1101` |
| Octal | `&` or `0o` | `&15`, `0o15` |

Letter case does not affect the result.
Use underscores to separate groups of digits.
The first character after a prefix must be a digit for that base.

These rules apply to comparisons, masks and addresses inside conditions.
`[1234]` reads address 1234 in decimal. `[$1234]` reads address 4660 in decimal.
The separate [address field](#addresses-and-symbols) always uses hexadecimal, including `00:0224`.

### Sources

| Input | Value | Maximum |
| --- | --- | --- |
| `A`, `F`, `B`, `C`, `D`, `E`, `H`, `L` | CPU register | 255 |
| `AF`, `BC`, `DE`, `HL`, `SP`, `PC` | Pair, stack pointer or program counter | 65535 |
| `IME` | Interrupt master enable | 1 |
| `LY`, `rLY`, `[LY]` | Byte in the named I/O register | 255 |
| `[$FF44]` | Byte at a fixed address | 255 |
| `[HL]`, `[SP]` | Byte at the address in a 16-bit register | 255 |

The comparison value and mask must fit the source.
Bracketed reads do not change the machine or trigger watchpoints.
`LY`, `rLY`, `[LY]` and `[$FF44]` all read the current scanline.

### Operators

| Operator | Meaning |
| --- | --- |
| `=` or `==` | Equal |
| `!=` | Unequal |
| `<` or `<=` | Less than, or less than or equal to |
| `>` or `>=` | Greater than, or greater than or equal to |
| `&` | Bitwise AND of the source and an unsigned mask before comparison |
| `&&` | Logical AND of complete comparisons |

In `A & &17 = 1`, the first ampersand applies the mask. The second begins an octal number.
The space between them is necessary.
The editor does not accept OR, arithmetic, parentheses or a register on the right.

### Examples

| Condition | Stop when |
| --- | --- |
| `F & $80 != 0` | The zero flag is set. |
| `SP < $D000` | The stack pointer is below `$D000`. |
| `[HL] != 0 && [$C000] = 42` | The byte at HL is nonzero and the byte at `$C000` equals 42. |
| `LY = 123 && A & %11 = 1` | The scanline is 123 and the low two bits of A are 01. |

[Open the condition editor screenshot](screenshots/condition-syntax.png) · [Follow a write in the debugger](../debugger/#stop-on-one-scanline)
