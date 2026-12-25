package buildclue

import (
	"context"
	_ "embed"
	"encoding/json"
	"errors"
	"fmt"
	"sync"

	"github.com/tetratelabs/wazero"
)

//go:embed buildclue.wasm
var binary []byte

// The module is compiled once, at the first call.
var load = sync.OnceValues(func() (func(context.Context, string, []byte) ([]byte, error), error) {
	ctx := context.Background()
	runtime := wazero.NewRuntime(ctx)
	compiled, err := runtime.CompileModule(ctx, binary)
	if err != nil {
		return nil, err
	}
	// Each call has an instance of its own: calls can run at the same time,
	// and the memory of a large project is given back.
	return func(ctx context.Context, name string, input []byte) ([]byte, error) {
		module, err := runtime.InstantiateModule(ctx, compiled, wazero.NewModuleConfig().WithName(""))
		if err != nil {
			return nil, err
		}
		defer module.Close(ctx)
		size := uint64(len(input))
		address, err := module.ExportedFunction("alloc").Call(ctx, size)
		if err != nil {
			return nil, err
		}
		if !module.Memory().Write(uint32(address[0]), input) {
			return nil, errors.New("input too large")
		}
		packed, err := module.ExportedFunction(name).Call(ctx, address[0], size)
		if err != nil {
			return nil, err
		}
		output, ok := module.Memory().Read(uint32(packed[0]>>32), uint32(packed[0]))
		if !ok {
			return nil, errors.New("answer out of memory")
		}
		// The memory goes away with the instance.
		return append([]byte(nil), output...), nil
	}, nil
})

func (o Options) given() map[string]any {
	given := map[string]any{}
	if o.Root != "" {
		given["root"] = o.Root
	}
	if o.NodeVersions != nil {
		given["nodeVersions"] = o.NodeVersions
	}
	if o.Tools != nil {
		given["tools"] = o.Tools
	}
	return given
}

// call runs an exported function on the files of a folder.
func call(name string, files map[string]string, paths []string, options map[string]any, result any) error {
	input := map[string]any{"options": options}
	if files != nil {
		input["files"] = files
	}
	if paths != nil {
		input["paths"] = paths
	}
	return callWith(name, input, result)
}

// callWith runs an exported function, and decodes its answer into result.
func callWith(name string, input map[string]any, result any) error {
	encoded, err := json.Marshal(input)
	if err != nil {
		return fmt.Errorf("buildclue: %w", err)
	}
	run, err := load()
	if err != nil {
		return fmt.Errorf("buildclue: %w", err)
	}
	output, err := run(context.Background(), name, encoded)
	if err != nil {
		return fmt.Errorf("buildclue: %w", err)
	}
	var answer struct {
		OK    json.RawMessage `json:"ok"`
		Error string          `json:"error"`
	}
	if err := json.Unmarshal(output, &answer); err != nil {
		return fmt.Errorf("buildclue: %w", err)
	}
	if answer.Error != "" {
		return fmt.Errorf("buildclue: %s", answer.Error)
	}
	return json.Unmarshal(answer.OK, result)
}
