package main

func kernel(caseID, seed, rounds uint32) uint32 {
	switch caseID {
	case 0:
		return prng(seed, rounds)
	case 1:
		return search(seed, rounds)
	case 2:
		return borrowState(seed, rounds)
	default:
		return treeWalk(seed, rounds)
	}
}

func advance(state uint32) uint32 {
	return state*5 + 1_013_904_223
}

func prng(state, rounds uint32) uint32 {
	for rounds >= 1024 {
		state = state*689_565_697 + 2_145_125_376
		rounds -= 1024
	}
	for rounds >= 16 {
		state = state*2_264_035_265 + 237_153_808
		rounds -= 16
	}
	for i := uint32(0); i < rounds; i++ {
		state = advance(state)
	}
	return state
}

func searchRound(state *uint32) uint32 {
	next := *state
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 1
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 2
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 3
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 4
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 5
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 6
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 7
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 8
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 9
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 10
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 11
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 12
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 13
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 14
	}
	next = advance(next)
	if next < 536_870_912 {
		*state = next
		return next + 15
	}
	next = advance(next)
	*state = next
	return next + 16
}

func search(seed, rounds uint32) uint32 {
	state, checksum := seed, seed
	for i := uint32(0); i < rounds; i++ {
		checksum += searchRound(&state)
	}
	return checksum
}

func mixState(left, right *uint32, flip bool) {
	next := advance(*left + *right)
	if flip {
		*right = next + *left
		*left = next
	} else {
		*left = next + *right
		*right = next
	}
}

func borrowState(seed, rounds uint32) uint32 {
	left, right := seed, uint32(2_654_435_769)
	for i := uint32(0); i < rounds; i++ {
		if left < 2_147_483_648 {
			mixState(&left, &right, false)
		} else {
			mixState(&left, &right, true)
		}
	}
	return left + right
}

// Specialize each depth. At depths 4–6 select away the children if pruned.
func visitDepth0(state uint32) uint32 {
	if state < 536_870_912 {
		return state
	}
	left := advance(state)
	right := left + 387_276_957
	return state + visitDepth1(left) + visitDepth1(right)
}

func visitDepth1(state uint32) uint32 {
	if state < 536_870_912 {
		return state
	}
	left := advance(state)
	right := left + 387_276_957
	return state + visitDepth2(left) + visitDepth2(right)
}

func visitDepth2(state uint32) uint32 {
	if state < 536_870_912 {
		return state
	}
	left := advance(state)
	right := left + 387_276_957
	return state + visitDepth3(left) + visitDepth3(right)
}

func visitDepth3(state uint32) uint32 {
	if state < 536_870_912 {
		return state
	}
	left := advance(state)
	right := left + 387_276_957
	return state + visitDepth4(left) + visitDepth4(right)
}

func visitDepth4(state uint32) uint32 {
	left := advance(state)
	right := left + 387_276_957
	children := visitDepth5(left) + visitDepth5(right)
	if state < 536_870_912 {
		return state
	}
	return state + children
}

func visitDepth5(state uint32) uint32 {
	left := advance(state)
	right := left + 387_276_957
	children := visitDepth6(left) + visitDepth6(right)
	if state < 536_870_912 {
		return state
	}
	return state + children
}

func visitDepth6(state uint32) uint32 {
	left := advance(state)
	right := left + 387_276_957
	children := left + right
	if state < 536_870_912 {
		return state
	}
	return state + children
}

func treeWalk(state, rounds uint32) uint32 {
	for i := uint32(0); i < rounds; i++ {
		state = visitDepth0(advance(state))
	}
	return state
}
