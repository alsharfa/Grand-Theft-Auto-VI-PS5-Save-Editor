// Character editing for indexed, decoded JSAV v3 story saves.
package main

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
)

// rawNode keeps individual JSON tokens backed by the original block. Mutations only
// replace the specified values. In particular, duplicate members in unrelated
// game objects, floating-point spelling and UTF-8/escape choices survive export.
type rawNode struct {
	start, end  int
	keys        []string
	children    []*rawNode
	replacement []byte
	changed     bool
}
type storyBlock struct {
	id         uint32
	start, end int
	raw        []byte
	root       *rawNode
}
type Story struct {
	source      []byte
	blocks      []*storyBlock
	index       map[uint32]*storyBlock
	jsonEnd     int
	fixedFooter bool
}

func ws(b byte) bool { return b == ' ' || b == '\r' || b == '\n' || b == '\t' }
func skipSpace(b []byte, i int) int {
	for i < len(b) && ws(b[i]) {
		i++
	}
	return i
}
func stringEnd(b []byte, i int) int {
	for i++; i < len(b); i++ {
		if b[i] == '\\' {
			i++
			continue
		}
		if b[i] == '"' {
			return i + 1
		}
	}
	return len(b)
}

// Call only on json.Valid input. Depth is bounded to keep untrusted input manageable.
func parseNode(b []byte, i, depth int) (*rawNode, int, error) {
	if depth > 256 {
		return nil, 0, errors.New("JSON nesting exceeds the supported limit")
	}
	i = skipSpace(b, i)
	n := &rawNode{start: i}
	tag := b[i]
	switch tag {
	case '{', '[':
		i = skipSpace(b, i+1)
		for b[i] != '}' && b[i] != ']' {
			if tag == '{' {
				end := stringEnd(b, i)
				var k string
				if err := json.Unmarshal(b[i:end], &k); err != nil {
					return nil, 0, err
				}
				n.keys = append(n.keys, k)
				i = skipSpace(b, end)
				i = skipSpace(b, i+1)
			}
			x, j, err := parseNode(b, i, depth+1)
			if err != nil {
				return nil, 0, err
			}
			n.children = append(n.children, x)
			i = skipSpace(b, j)
			if b[i] == ',' {
				i = skipSpace(b, i+1)
			}
		}
		i++
	case '"':
		i = stringEnd(b, i)
	default:
		for i < len(b) && !ws(b[i]) && b[i] != ',' && b[i] != ']' && b[i] != '}' {
			i++
		}
	}
	n.end = i
	return n, i, nil
}
func (n *rawNode) at(seg any) (*rawNode, error) {
	switch k := seg.(type) {
	case int:
		if k >= 0 && k < len(n.children) && n.keys == nil {
			return n.children[k], nil
		}
	case string:
		var found *rawNode
		for i, s := range n.keys {
			if s == k {
				if found != nil {
					return nil, fmt.Errorf("ambiguous object key %s", k)
				}
				found = n.children[i]
			}
		}
		if found != nil {
			return found, nil
		}
	}
	return nil, fmt.Errorf("missing path segment %v", seg)
}
func (n *rawNode) emit(dst *bytes.Buffer, b []byte) {
	if n.replacement != nil {
		dst.Write(n.replacement)
		return
	}
	if !n.changed {
		dst.Write(b[n.start:n.end])
		return
	}
	last := n.start
	for _, child := range n.children {
		if child.changed {
			dst.Write(b[last:child.start])
			child.emit(dst, b)
			last = child.end
		}
	}
	dst.Write(b[last:n.end])
}
func (n *rawNode) value(raw []byte) (any, error) {
	if n.replacement != nil {
		return decodeValue(n.replacement)
	}
	switch raw[n.start] {
	case '{':
		m := make(map[string]any, len(n.keys))
		for i, k := range n.keys {
			if _, dup := m[k]; dup {
				return nil, fmt.Errorf("ambiguous object key %s", k)
			}
			v, e := n.children[i].value(raw)
			if e != nil {
				return nil, e
			}
			m[k] = v
		}
		return m, nil
	case '[':
		a := make([]any, len(n.children))
		for i, c := range n.children {
			v, e := c.value(raw)
			if e != nil {
				return nil, e
			}
			a[i] = v
		}
		return a, nil
	default:
		return decodeValue(raw[n.start:n.end])
	}
}
func decodeValue(b []byte) (any, error) {
	switch b[0] {
	case 't':
		return true, nil
	case 'f':
		return false, nil
	case 'n':
		return nil, nil
	case '"':
		var s string
		e := json.Unmarshal(b, &s)
		return s, e
	case '{', '[':
		n, _, e := parseNode(b, 0, 0)
		if e != nil {
			return nil, e
		}
		return n.value(b)
	}
	s := string(b)
	if x, e := strconv.ParseInt(s, 10, 64); e == nil {
		return x, nil
	}
	if !bytes.ContainsAny(b, ".eE") {
		return json.Number(s), nil
	}
	f, e := strconv.ParseFloat(s, 64)
	return f, e
}
func parseStory(data []byte) (*Story, error) {
	if len(data) < 16 || len(data) > 64<<20 || string(data[:4]) != "JSAV" || binary.LittleEndian.Uint32(data[4:8]) != 3 {
		return nil, errors.New("select a decoded JSAV v3 story save (SARC0000 or memory.dat)")
	}
	u := binary.LittleEndian.Uint32
	code, script := int(u(data[8:12])), int(u(data[12:16]))
	count := code + script
	if count < 1 || count > 65536 || 16+20*count > len(data) {
		return nil, errors.New("invalid JSAV directory")
	}
	s := &Story{source: data, index: make(map[uint32]*storyBlock)}
	directoryEnd := 16 + 20*count
	pos := (directoryEnd + 15) &^ 15
	if pos > len(data) || !zero(data[directoryEnd:pos]) {
		return nil, errors.New("unsupported directory padding")
	}
	consume := func(str string) bool {
		if !bytes.HasPrefix(data[pos:], []byte(str)) {
			return false
		}
		pos += len(str)
		return true
	}
	if !consume("{\"CodeSaveBlocks\":[\r\n") {
		return nil, errors.New("invalid code block header")
	}
	for i := 0; i < count; i++ {
		if i == code {
			if !consume("],\r\n\"ScriptSaveBlocks\":[\r\n") {
				return nil, errors.New("invalid script header")
			}
		} else if i > 0 && !consume(",\r\n") {
			return nil, errors.New("invalid JSAV separator")
		}
		idx := 16 + 20*i
		id := u(data[idx:])
		start := int(u(data[idx+12:]))
		size := int(u(data[idx+16:]))
		if s.index[id] != nil || u(data[idx+4:]) != 1 || u(data[idx+8:]) != 0 || start != pos || size < 4 || size > len(data)-start {
			return nil, errors.New("invalid or duplicate JSAV directory entry")
		}
		raw := data[start : start+size]
		wrapper := "$0x7a47cb05"
		if i >= code {
			wrapper = "$0x24d043f2"
		}
		if !bytes.HasPrefix(raw, []byte(fmt.Sprintf("{\"%s\":{\"$0x%08x\":", wrapper, id))) || !bytes.HasSuffix(raw, []byte("}}")) || !json.Valid(raw) {
			return nil, fmt.Errorf("invalid JSON in block %08x", id)
		}
		block := &storyBlock{id: id, start: start, end: start + size, raw: raw}
		s.index[id] = block
		s.blocks = append(s.blocks, block)
		pos += size
	}
	if script == 0 && !consume("],\r\n\"ScriptSaveBlocks\":[\r\n") {
		return nil, errors.New("missing script header")
	}
	if !consume("]\r\n}") {
		return nil, errors.New("invalid JSAV footer")
	}
	s.jsonEnd = pos
	tail := data[pos:]
	if !zero(tail) || len(tail) == 0 || !(len(data) == (pos+16)&^15 || len(tail) == 5) {
		return nil, errors.New("unsupported JSAV padding")
	}
	s.fixedFooter = len(tail) == 5 && len(data)%16 != 0
	return s, nil
}
func zero(b []byte) bool {
	for _, x := range b {
		if x != 0 {
			return false
		}
	}
	return true
}
func (s *Story) locate(path []any) (*storyBlock, []*rawNode, error) {
	if len(path) == 0 {
		return nil, nil, errors.New("missing block id")
	}
	id, ok := path[0].(uint32)
	if !ok {
		if v, yes := path[0].(int); yes && v >= 0 && uint64(v) <= 0xffffffff {
			id = uint32(v)
			ok = true
		}
	}
	block := s.index[id]
	if !ok || block == nil {
		return nil, nil, fmt.Errorf("missing block %v", path[0])
	}
	if block.root == nil {
		n, _, e := parseNode(block.raw, 0, 0)
		if e != nil {
			return nil, nil, e
		}
		block.root = n
	}
	wrapper := block.root
	if len(wrapper.children) != 1 || len(wrapper.children[0].children) != 1 {
		return nil, nil, errors.New("invalid JSAV wrapper")
	}
	cur := wrapper.children[0].children[0]
	nodes := []*rawNode{wrapper, wrapper.children[0], cur}
	for _, seg := range path[1:] {
		c, e := cur.at(seg)
		if e != nil {
			return nil, nil, e
		}
		cur = c
		nodes = append(nodes, c)
	}
	return block, nodes, nil
}
func (s *Story) Get(path ...any) (any, error) {
	b, n, e := s.locate(path)
	if e != nil {
		return nil, e
	}
	return n[len(n)-1].value(b.raw)
}
func (s *Story) Set(v any, path ...any) error {
	b, n, e := s.locate(path)
	if e != nil {
		return e
	}
	raw, e := json.Marshal(v)
	if e != nil {
		return e
	}
	leaf := n[len(n)-1]
	if bytes.Equal(raw, b.raw[leaf.start:leaf.end]) && !leaf.changed {
		return nil
	}
	for _, x := range n {
		x.changed = true
	}
	leaf.replacement = raw
	// Structural replacements may be followed by another edit to an appended row.
	// Reindex only the affected block when a container changes shape.
	if raw[0] == '[' || raw[0] == '{' {
		var out bytes.Buffer
		b.root.emit(&out, b.raw)
		b.raw = out.Bytes()
		b.root = nil
	}
	return nil
}

// Append preserves all existing array elements byte for byte, including nested records.
func (s *Story) Append(v any, path ...any) error {
	b, n, e := s.locate(path)
	if e != nil {
		return e
	}
	leaf := n[len(n)-1]
	if b.raw[leaf.start] != '[' {
		return errors.New("append target is not an array")
	}
	var orig bytes.Buffer
	leaf.emit(&orig, b.raw)
	raw, e := json.Marshal(v)
	if e != nil {
		return e
	}
	prev := orig.Bytes()
	dst := make([]byte, 0, len(prev)+len(raw)+1)
	dst = append(dst, prev[:len(prev)-1]...)
	if len(leaf.children) != 0 {
		dst = append(dst, ',')
	}
	dst = append(dst, raw...)
	dst = append(dst, ']')
	for _, x := range n {
		x.changed = true
	}
	leaf.replacement = dst
	var out bytes.Buffer
	b.root.emit(&out, b.raw)
	b.raw = out.Bytes()
	b.root = nil
	return nil
}
func (s *Story) bytes() ([]byte, error) {
	var out bytes.Buffer
	last := 0
	type area struct{ off, n int }
	areas := make([]area, 0, len(s.blocks))
	for _, b := range s.blocks {
		out.Write(s.source[last:b.start])
		start := out.Len()
		if b.root != nil && b.root.changed {
			b.root.emit(&out, b.raw)
		} else {
			out.Write(b.raw)
		}
		areas = append(areas, area{start, out.Len() - start})
		last = b.end
	}
	out.Write(s.source[last:s.jsonEnd])
	if s.fixedFooter {
		out.Write(s.source[s.jsonEnd:])
	} else {
		out.Write(make([]byte, 16-out.Len()%16))
	}
	data := out.Bytes()
	for i, p := range areas {
		at := 16 + 20*i
		binary.LittleEndian.PutUint32(data[at+12:], uint32(p.off))
		binary.LittleEndian.PutUint32(data[at+16:], uint32(p.n))
	}
	if _, e := parseStory(data); e != nil {
		return nil, e
	}
	return data, nil
}
