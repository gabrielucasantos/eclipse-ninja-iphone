// O que o motor (nativo/src/lib.rs) oferece ao Swift.
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint64_t motor, imagens, quadros, baixados, do_aparelho;
    uint64_t antecipado, antecipado_total, antecipado_falhas;
    uint64_t som_segundos;
    uint64_t logica, desenho, limpeza;
    uint64_t trocas_ms, eventos_ms, fora_da_tela_ms, coleta_ms, trocas, fora_da_tela, acordadas, guardadas;
    uint32_t som_pico, pontos;
    bool antecipando, antecipando_tudo, em_luta, reparando;
    uint64_t reparados;
} Numeros;

bool en_preparar(const char *pasta, const char *registro);
void en_entrar(uint32_t servidor, const char *usuario, const char *senha);
char *en_estado(void);
void en_liberar(char *texto);
char *en_abrir(void *camada, uint32_t largura, uint32_t altura, uint32_t pontos);
char *en_quadro(void);
// O autocombate: usa as esotéricas pelo jogador, só dentro das lutas dele.
void en_combate(bool ligar);
char *en_aviso(void);
void en_fechar(void);
void en_segundo_plano(bool sim);
void en_redimensionar(uint32_t largura, uint32_t altura, uint32_t pontos);
void en_toque(uint32_t tipo, double x, double y);
bool en_teclado(void);
void en_fechar_teclado(void);
void en_escrever(const char *texto);
void en_apagar(void);
void en_som(float *saida, size_t amostras);
void en_limpar(void);
Numeros en_numeros(void);
uint64_t en_pico_das_temporarias(void);
uint64_t en_imagens_criadas(void);
uint64_t en_envios(void);
// 0 Força, 1 Coração, 2 Vontade, 3 PvP, 4 Evoluir, 5 Teste do Ápice, 6 padrão do ranking, 7 raposa,
// 8 Stack, 9 Teste Shinobi.
// A patente só conta no Ápice; no Teste Shinobi é o andar, ou 0 para aquele em que o jogador está. Pede tudo de novo ao servidor.
void en_montar_comp(int32_t aba, int32_t patente);
char *en_comp(void);
// Vitórias das últimas lutas de PvP, vezes 100, mais quantas lutas foram.
int32_t en_placar(void);
// Quatro "ninja:casa" separados por vírgula; patente -1 é a formação normal. Resto é o para_o_resto da sugestão,
// para deixar tudo pronto, ou vazio para mexer só na formação. O andamento sai em en_aplicacao.
void en_aplicar(int32_t patente, const char *time, const char *resto);
// saudar, missoes, arvore, presentes, fontes e atividade, separados por vírgula. O andamento também sai em en_aplicacao.
char *en_aplicacao(void);
void en_baixar(bool tudo);
void en_reparar(void);
void en_baixar_jogando(void);
void en_parar_de_baixar(void);
void en_provar_video(const char *pasta); // só no simulador

// Rede do iOS para os arquivos (nativo/src/rede.rs).
typedef void (*Pedir)(const char *endereco, uint64_t inicio, void *alca);
void en_usar_rede(Pedir pedir);
bool en_rede_resposta(void *alca, uint16_t status, uint64_t inicio);
bool en_rede_dados(void *alca, const uint8_t *dados, size_t tamanho);
void en_rede_fim(void *alca, const char *erro);
