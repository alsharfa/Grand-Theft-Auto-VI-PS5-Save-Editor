package main

import (
	"fmt"
	"math"
)

const walletInvBlock uint32 = 0xd3f59a5e

// Resolve the pocket through its registered wallet parent. Other cash stacks in this
// very same inventory include family savings and property cash, so the item ID alone
// cannot identify the wallet.
func walletStack(s *Story, who statOwner) (statCell, error) {
	rows, err := statSize(s, walletInvBlock, "$0x789bdd41")
	if err != nil {
		return statCell{}, err
	}
	group := -1
	for i := 0; i < rows; i++ {
		n, e := statInt(s, walletInvBlock, "$0x789bdd41", i, "$0x3e226822")
		if e != nil {
			return statCell{}, e
		}
		if statHash(n.value, who.inventory) {
			if group != -1 {
				return statCell{}, fmt.Errorf("duplicate wallet inventory owner")
			}
			group = i
		}
	}
	if group < 0 {
		return statCell{}, fmt.Errorf("wallet inventory is absent")
	}
	root := []any{walletInvBlock, "$0x789bdd41", group}
	base := statSub(root, "$0xfc8f2620")
	type col struct{ key, kind string }
	keys := []col{{"$0xb4bfeab1", "int64_array"}, {"$0xc5730137", "int_array"}, {"$0xbe8e255c", "int_array"}, {"$0x12ae4287", "int_array"}, {"$0xe3fead7a", "int64_array"}}
	var cols [5][]int64
	for j, c := range keys {
		cols[j], err = statInts(s, c.kind, statSub(base, c.key)...)
		if err != nil {
			return statCell{}, err
		}
		if len(cols[j]) != len(cols[0]) {
			return statCell{}, fmt.Errorf("wallet inventory column lengths disagree")
		}
	}
	ids, parents, items, slots, counts := cols[0], cols[1], cols[2], cols[3], cols[4]
	parentRefs, err := statInts(s, "int64_array", statSub(root, "$0xd558e4da")...)
	if err != nil {
		return statCell{}, err
	}
	reg, err := statInts(s, "int_array", statSub(root, "$0xabb1e011")...)
	if err != nil {
		return statCell{}, err
	}
	parent, stack := -1, -1
	for i, item := range items {
		if statHash(item, 0xed7f9a66) {
			if parent != -1 {
				return statCell{}, fmt.Errorf("wallet parent is ambiguous")
			}
			parent = i
		}
	}
	if parent < 0 || counts[parent] != 1 {
		return statCell{}, fmt.Errorf("one registered wallet parent is required")
	}
	for i, id := range ids {
		if i != parent && id == ids[parent] {
			return statCell{}, fmt.Errorf("duplicate wallet container ID")
		}
		if !statHash(items[i], 0x7c407083) {
			continue
		}
		pi := parents[i]
		if pi < 0 || pi >= int64(len(parentRefs)) {
			return statCell{}, fmt.Errorf("currency parent index outside registry")
		}
		if parentRefs[pi] != ids[parent] {
			continue
		}
		if !statHash(slots[i], 0xf8248dc6) || stack >= 0 {
			return statCell{}, fmt.Errorf("ambiguous currency child of wallet")
		}
		stack = i
	}
	if stack < 0 {
		return statCell{}, fmt.Errorf("wallet has no allocated cash stack")
	}
	for i, id := range ids {
		if i != stack && id == ids[stack] {
			return statCell{}, fmt.Errorf("duplicate wallet cash ID")
		}
	}
	for _, row := range []int{parent, stack} {
		hits := 0
		for _, tag := range reg {
			if tag == int64(row)*16+1 {
				hits++
			}
		}
		if hits != 1 {
			return statCell{}, fmt.Errorf("wallet item registration is missing or duplicated")
		}
	}
	return statCell{statSub(base, "$0xe3fead7a", "$data", stack), counts[stack]}, nil
}

func readWallet(s *Story, who string) (statRecord, error) {
	owner, err := resolveStatOwner(who)
	if err != nil {
		return statRecord{}, err
	}
	stack, err := walletStack(s, owner)
	if err != nil {
		return statRecord{}, err
	}
	table, err := readStatTable(s, "$0x97232209", "int64_array")
	if err != nil {
		return statRecord{}, err
	}
	var rec [4]statCell
	for i, k := range []uint32{0xf910bc27, 0x6cd9e9f2, 0xb2b08393, 0xfac57990} {
		rec[i], err = table.lookup(k, 0, owner.hash)
		if err != nil {
			return statRecord{}, err
		}
		if rec[i].value < 0 || rec[i].value > math.MaxInt32 {
			return statRecord{}, fmt.Errorf("cash statistic outside supported range")
		}
	}
	checking, pocket, stash, total := rec[0], rec[1], rec[2], rec[3]
	if stack.value != pocket.value || total.value != checking.value+pocket.value+stash.value {
		return statRecord{}, fmt.Errorf("wallet stack and scoped money statistics disagree")
	}
	available := int64(math.MaxInt32) - checking.value - stash.value
	if available < 1 {
		return statRecord{}, fmt.Errorf("checking and stash already use the full tracked cash limit; no positive wallet amount fits")
	}
	var limits *fieldRange
	if available < 20000 {
		limits = &fieldRange{1, available}
	}
	return statRecord{value: pocket.value, limits: limits, plan: func(v int64) ([]statChange, error) {
		newTotal := total.value - pocket.value + v
		if newTotal > math.MaxInt32 {
			return nil, fmt.Errorf("the combined cash total exceeds %d", math.MaxInt32)
		}
		return []statChange{{stack, v}, {pocket, v}, {total, newTotal}}, nil
	}}, nil
}

func walletFields(s *Story) ([]Field, []string) {
	f := pairedStatField("wallet", "Money", "Pocket cash", "Character wallet, pocket-cash statistic and combined cash total. Checking and savings are separate accounts. An allocated wallet accepts 1 to 20,000.", 1, 20000, readWallet)
	f, w := loadPairedStat(s, f, readWallet)
	return []Field{f}, w
}
