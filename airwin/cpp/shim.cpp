// A C interface to airwin2rack's registry of every Airwindows effect (airwin/airwin2rack, Paul
// Walker's Airwindows Consolidated, MIT), for airwin/src/lib.rs. Its own AirwinRegistry.cpp is not
// built: it reads the documentation through CMakeRC, which Rust's build does not have, and the
// documentation is read from the files instead (airwin/build.rs). So the registry's statics are
// defined here, before ModuleAdd.h, whose every line registers one effect as the program starts.

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>
#include <new>

#include "AirwinRegistry.h"

std::vector<AirwinRegistry::awReg> AirwinRegistry::registry;
std::set<std::string> AirwinRegistry::categories;
std::vector<int> AirwinRegistry::fxAlphaOrdering;
std::vector<int> AirwinRegistry::fxChrisOrdering;
std::map<std::string, std::vector<std::string>> AirwinRegistry::fxByCategory;
std::map<std::string, std::vector<std::string>> AirwinRegistry::fxByCategoryChrisOrder;
std::unordered_map<std::string, int> AirwinRegistry::nameToIndex;
std::map<std::string, std::unordered_set<std::string>> AirwinRegistry::namesByCollection;

#include "ModuleAdd.h"

// Every C++ allocation, which is this library's alone in the program, comes zeroed: some effects
// leave members unset when they are made (Slew2 its dither's state), which would begin as
// whatever the memory last held, and so sound otherwise from one instance to the next. Zeroed,
// each begins at 0, every time.
void *operator new(std::size_t size)
{
    void *memory = std::calloc(1, size ? size : 1);
    if (!memory)
        throw std::bad_alloc();
    return memory;
}
void *operator new[](std::size_t size) { return operator new(size); }
void operator delete(void *memory) noexcept { std::free(memory); }
void operator delete[](void *memory) noexcept { std::free(memory); }
void operator delete(void *memory, std::size_t) noexcept { std::free(memory); }
void operator delete[](void *memory, std::size_t) noexcept { std::free(memory); }

namespace
{
// The rand() state of the instance being made or played on this thread; none between.
thread_local uint32_t *current_rand = nullptr;
uint32_t no_instance_rand = 1;
// Its hiss counters (cpp/rand.h), likewise.
thread_local int *current_noise = nullptr;
int no_instance_noise[2] = {0, 850010};

struct Instance
{
    std::unique_ptr<AirwinConsolidatedBase> effect;
    uint32_t rand_state;
    // Where the effects' static counters began.
    int noise[2] = {0, 850010};
};

// Copies at most `size - 1` bytes of what the effect wrote, and ends it.
void copy_out(const char *from, char *to, int size)
{
    if (size <= 0)
        return;
    std::strncpy(to, from, size - 1);
    to[size - 1] = 0;
}
} // namespace

int &calmsynth_airwin_noise(int which) { return (current_noise ? current_noise : no_instance_noise)[which]; }

extern "C"
{
    // A linear congruential generator, its 15 bits as MSVC's rand() gives them (RAND_MAX 32767),
    // which is what the effects were written against.
    int calmsynth_airwin_rand(void)
    {
        uint32_t *state = current_rand ? current_rand : &no_instance_rand;
        *state = *state * 1103515245u + 12345u;
        return (int)((*state >> 16) & 0x7FFF);
    }

    int calmsynth_airwin_count(void) { return (int)AirwinRegistry::registry.size(); }

    const char *calmsynth_airwin_name(int index) { return AirwinRegistry::registry[index].name.c_str(); }

    const char *calmsynth_airwin_category(int index)
    {
        return AirwinRegistry::registry[index].category.c_str();
    }

    const char *calmsynth_airwin_what(int index)
    {
        return AirwinRegistry::registry[index].whatText.c_str();
    }

    int calmsynth_airwin_chris_order(int index) { return AirwinRegistry::registry[index].catChrisOrdering; }

    int calmsynth_airwin_parameters(int index) { return AirwinRegistry::registry[index].nParams; }

    // A new instance of effect `index`, its rand() seeded with `seed`; freed by
    // calmsynth_airwin_free. Allocates.
    // Some effects read the sample rate as they are made, before it can be set, from the default
    // every new one starts with; so that is set to it first, one making at a time.
    void *calmsynth_airwin_new(int index, float sample_rate, uint32_t seed)
    {
        static std::mutex making;
        std::lock_guard<std::mutex> lock(making);
        auto *instance = new Instance{nullptr, seed};
        AirwinConsolidatedBase::defaultSampleRate = sample_rate;
        current_rand = &instance->rand_state;
        instance->effect = AirwinRegistry::registry[index].generator();
        current_rand = nullptr;
        instance->effect->setSampleRate(sample_rate);
        return instance;
    }

    void calmsynth_airwin_free(void *instance) { delete static_cast<Instance *>(instance); }

    float calmsynth_airwin_get(void *instance, int parameter)
    {
        return static_cast<Instance *>(instance)->effect->getParameter(parameter);
    }

    void calmsynth_airwin_set(void *instance, int parameter, float value)
    {
        static_cast<Instance *>(instance)->effect->setParameter(parameter, value);
    }

    // The parameter's name, its display of its value now, and its unit's label, each into `text`
    // of `size` bytes.
    void calmsynth_airwin_parameter_name(void *instance, int parameter, char *text, int size)
    {
        char written[256] = {0};
        static_cast<Instance *>(instance)->effect->getParameterName(parameter, written);
        copy_out(written, text, size);
    }

    void calmsynth_airwin_parameter_display(void *instance, int parameter, char *text, int size)
    {
        char written[256] = {0};
        static_cast<Instance *>(instance)->effect->getParameterDisplay(parameter, written);
        copy_out(written, text, size);
    }

    void calmsynth_airwin_parameter_label(void *instance, int parameter, char *text, int size)
    {
        char written[256] = {0};
        static_cast<Instance *>(instance)->effect->getParameterLabel(parameter, written);
        copy_out(written, text, size);
    }

    // `frames` samples of each channel through the effect, from `in_*` to `out_*`, which are
    // other buffers. Allocates nothing.
    void calmsynth_airwin_process(void *instance, float *in_left, float *in_right, float *out_left,
                                  float *out_right, int frames)
    {
        auto *it = static_cast<Instance *>(instance);
        float *inputs[2] = {in_left, in_right};
        float *outputs[2] = {out_left, out_right};
        current_rand = &it->rand_state;
        current_noise = it->noise;
        it->effect->processReplacing(inputs, outputs, frames);
        current_rand = nullptr;
        current_noise = nullptr;
    }
}
