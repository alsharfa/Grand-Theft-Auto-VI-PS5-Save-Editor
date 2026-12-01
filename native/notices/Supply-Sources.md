# Supplies in the item picker

The supplies section recognizes 89 item and storage-slot combinations. Each control checks the selected character’s container and the six native columns for ordinary inventory items. The editor records source quality in each field's description.

| Evidence | Combinations | What was checked |
| --- | ---: | --- |
| Named rows from the supplied saves | 35 | The PS5 story files contain the actual items under the expected parent and slot. |
| Additional rows from the supplied saves | 37 | The original story data contains a standalone pocket item, carried commodity or coupon under the expected parent, with a false equipped flag. The item and its slot are known. Its retail name remains unresolved. |
| Additional named tools with documented slots | 3 | The published PS5 item dictionary identifies the Cut-Off Tool, Relay Box and Snap Gun in the tool slot. |
| Additional named items with local archive evidence | 7 | The supplied `data.rpf` contains the ID and the published PS5 item dictionary reports the item in a research inventory. Shelf, pocket or tool placement follows the corresponding named item family. |
| Additional named items from a PS5 inventory dictionary | 7 | The published PS5 dictionary supplies both an item name and its occurrence in research saves. The destination follows that item's named family. |

The ordinary inventory row contains an item ID, unique instance ID, quantity, parent reference, slot and equipped flag. New rows are made from a checked standalone leaf under the same destination parent and are inserted into the character's saved index. The item picker can populate a previously empty pocket when another such leaf exists under the same character. IDs for the new rows are generated in the destination parent's namespace. Fields for absent unresolved items are capped at the highest quantity actually observed for that ID. An already-owned unresolved singleton is shown as information.

The 294 hunting-loot identifiers in the public catalog lack a native PS5 storage mapping in the supplied files. These remain searchable references. `0xADD53A2D` is the saved item found under the carried-commodity slot. Its identity is unresolved.

## Sources

- Supplied PPSA01547 manual and autosave, and PPSA38500 decoded Thrillbillies autosave. Checked the JSAV inventory tables, the row's original parent/slot/flag, index membership and cross-references.
- The three additional documented tool slots and the named family items use the [NotHGM PS5 inventory item dictionary](https://github.com/NotHGM/gta6-hash-database/blob/142d9e6ea41483ddb558f89e67155f9fc57db8d3/data/save/items.tsv). Every extra named entry is marked as occurring in that source's sampled saves. The dictionary distinguishes names and evidence confidence.
- The additional local `data.rpf` matches include the Sandwich at `0x5225AD0`, the Dye Pack Jammer at `0xE02D90`, and five named beer or wine IDs in the drinks block beginning at `0x2A40000`.

## Export verification

On original copies, the combined regression granted 91 missing items across both inventories of the PPSA01547 manual slot, and 60 on the supplied PPSA38500 autosave. Each export reopened with its requested values. Independent checks compared the original rows, native column lengths, appended index entries, target slot and parent namespace, other inventory owners, all other ZIP members, and the other 81 JSAV blocks. A request for an unrecognized inventory item was rejected without creating output. Retail names for unresolved hashes and in-game usability remain unverified.
