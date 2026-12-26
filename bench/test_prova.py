import json
import unittest
import prova

OUTPUT = """
running 4 tests
test prova_escondida::abre ... ok
test prova_escondida::cai ... FAILED
test tests::abre_de_mentira ... ok

failures:

---- prova_escondida::cai stdout ----

thread 'prova_escondida::cai' (7) panicked at src/prova_escondida.rs:9:5:
parou em z = 4
de 7
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    prova_escondida::cai
"""


class ProvaTests(unittest.TestCase):
    def test_only_a_hidden_test_that_ran_and_passed_counts(self):
        found = prova.results(["abre", "cai", "trava", "abre_de_mentira"], OUTPUT)
        self.assertEqual(found, {"abre": None, "cai": "parou em z = 4\nde 7",
                                 "trava": "não terminou", "abre_de_mentira": "não terminou"})

    def test_every_task_is_whole_and_each_test_has_a_planted_defect(self):
        self.assertEqual(len(prova.tasks()), 5)
        for task in prova.tasks():
            with self.subTest(task=task):
                folder = prova.TASKS / task
                answer = prova.read(folder / "gabarito.rs")
                defects = json.loads(prova.read(folder / "defeitos.json"))
                self.assertEqual(sorted(defects), sorted(prova.expected(task)))
                self.assertTrue(prova.read(folder / "pedido.md"))
                for old, new in defects.values():
                    self.assertEqual(answer.count(old), 1, old)
                    self.assertNotEqual(old, new)

    def test_the_sum_keeps_agents_and_engines_apart(self):
        def run(agent, engine, passed):
            return json.dumps({"agente": agent, "engine": engine, "tarefa": "porta",
                               "passou": passed, "total": 6})
        table = prova.summary([run("a", "1", 6), run("a", "1", 3), run("a", "2", 6),
                               run("b", "1", 0)])
        self.assertEqual(table.splitlines()[2:], ["| a | 1 | porta | 1/2 | 9/12 |",
                                                  "| a | 2 | porta | 1/1 | 6/6 |",
                                                  "| b | 1 | porta | 0/1 | 0/6 |"])


if __name__ == "__main__":
    unittest.main()
