// O que o motor (nativo/src/lib.rs) oferece ao Swift.
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint64_t motor, imagens, quadros, baixados, do_aparelho;
    uint64_t antecipado, antecipado_total, antecipado_falhas;
    bool antecipando;
} Numeros;

bool en_preparar(const char *pasta, const char *registro);
void en_entrar(uint32_t servidor, const char *usuario, const char *senha);
char *en_estado(void);
void en_liberar(char *texto);
char *en_abrir(void *camada, uint32_t largura, uint32_t altura);
char *en_quadro(void);
void en_fechar(void);
void en_pausar(bool sim);
void en_redimensionar(uint32_t largura, uint32_t altura);
void en_toque(uint32_t tipo, double x, double y);
bool en_teclado(void);
void en_fechar_teclado(void);
void en_escrever(const char *texto);
void en_apagar(void);
void en_som(float *saida, size_t amostras);
Numeros en_numeros(void);
void en_baixar(bool tudo);
void en_parar_de_baixar(void);
