package main

// #include <stdint.h>
import "C"

//export akrilogos_benchmark
func akrilogos_benchmark(caseID, seed, rounds C.uint32_t) C.uint32_t {
	return C.uint32_t(kernel(uint32(caseID), uint32(seed), uint32(rounds)))
}

func main() {}
